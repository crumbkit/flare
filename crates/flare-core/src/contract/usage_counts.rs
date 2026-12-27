//! The [`UsageCounts`] contract suite. Each function seeds the share,
//! grant, comment, response and team stores through their own traits and
//! then counts, so the caller passes new, empty stores that the counter
//! reads.

use super::{Clause, Violation, ensure, fixture, unexpected};
use crate::teams::{Audience, Team, TeamName, TeamState, TeamStore};
use crate::usage::{Budget, Usage, UsageCounts, UsageError, Weeks};
use crate::{
    CommentBody, CommentId, CommentKey, CommentStore, DocumentText, GrantStore, GrantWrite,
    Grantee, Granter, NewComment, NewLink, NewShare, NewVersion, Person, PersonId, ResponseStore,
    Role, ShareContent, ShareId, ShareStore, ShareTitle, ShareVersion, Timestamp,
};
use std::time::Duration;

/// Seconds in a day.
const DAY: u64 = 24 * 60 * 60;

/// Monday 7 December 2026, 00:00 UTC: the start of the week the counts
/// are made in.
pub const MONDAY: u64 = 1_796_601_600;

/// The stores a count reads, and the counter.
#[derive(Debug)]
#[non_exhaustive]
pub struct UsageStores<'a, S, G, C, R, T, U> {
    /// The share store.
    pub shares: &'a S,
    /// The grant store.
    pub grants: &'a G,
    /// The comment store.
    pub comments: &'a C,
    /// The response store.
    pub responses: &'a R,
    /// The team store.
    pub teams: &'a T,
    /// The counter over those stores.
    pub usage: &'a U,
}

impl<'a, S, G, C, R, T, U> UsageStores<'a, S, G, C, R, T, U> {
    /// The stores and the counter.
    pub fn new(
        shares: &'a S,
        grants: &'a G,
        comments: &'a C,
        responses: &'a R,
        teams: &'a T,
        usage: &'a U,
    ) -> Self {
        Self {
            shares,
            grants,
            comments,
            responses,
            teams,
            usage,
        }
    }
}

/// The people, title and content the suite writes.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct UsageFixture {
    ana: PersonId,
    jo: PersonId,
    team_owner: Person,
    title: ShareTitle,
    content: ShareContent,
}

impl UsageFixture {
    /// The standard fixture.
    ///
    /// # Errors
    ///
    /// Returns a [`Violation`] if a constant of the fixture is refused by
    /// its type, which means this crate is broken.
    pub fn standard() -> Result<Self, Violation> {
        Ok(Self {
            ana: fixture(PersonId::try_from("ana@example.org"))?,
            jo: fixture(PersonId::try_from("jo@example.org"))?,
            team_owner: fixture(Person::try_from("ana@example.org"))?,
            title: fixture(ShareTitle::try_from("Usage notes"))?,
            content: ShareContent::Document(fixture(DocumentText::try_from("# Notes\n"))?),
        })
    }

    fn share(&self, tag: u8, owner: &PersonId, at: u64) -> NewShare {
        NewShare::new(
            id(tag),
            owner.clone(),
            self.title.clone(),
            self.content.clone(),
            Timestamp::from_secs(at),
        )
    }

    fn comment(
        &self,
        tag: u8,
        flare: u8,
        parent: Option<u8>,
        at: u64,
    ) -> Result<NewComment, Violation> {
        Ok(NewComment::new(
            CommentId::from_random([tag; 16]),
            id(flare),
            parent.map(|parent| CommentId::from_random([parent; 16])),
            self.jo.clone(),
            fixture(CommentBody::try_from("A comment"))?,
            fixture(CommentKey::try_from(format!("key-{tag}").as_str()))?,
            Timestamp::from_secs(at),
        ))
    }

    fn team(&self, name: &str) -> Result<Team, Violation> {
        Ok(Team::new(
            fixture(TeamName::try_from(name))?,
            self.team_owner.clone(),
            Timestamp::from_secs(MONDAY - 30 * DAY),
            TeamState::Active,
            1,
        ))
    }
}

fn id(tag: u8) -> ShareId {
    ShareId::from_random([tag; 16])
}

/// The 12 complete weeks before the week of [`MONDAY`].
#[must_use]
pub fn weeks() -> Weeks {
    Weeks::before(Timestamp::from_secs(MONDAY + 60), 12)
}

/// A budget that no clause reaches.
fn ample() -> Budget {
    Budget::new(crate::clock::instant() + Duration::from_secs(60), 1_000_000)
}

/// Writes two shares of Ana in the last complete week, one on Sunday at
/// 23:59:59, a share of Jo in the current week and one before the twelve
/// weeks, a second version, an everyone grant and a person grant, three
/// comments of which one is deleted, three response links from two
/// responses, and two teams of which one is being deleted.
async fn seed<S, G, C, R, T, U>(
    stores: &UsageStores<'_, S, G, C, R, T, U>,
    people: &UsageFixture,
) -> Result<(), Violation>
where
    S: ShareStore,
    G: GrantStore,
    C: CommentStore,
    R: ResponseStore,
    T: TeamStore,
{
    let shares = [
        people.share(1, &people.ana, MONDAY - 2 * DAY),
        people.share(2, &people.ana, MONDAY - 1),
        people.share(3, &people.jo, MONDAY + 10),
        people.share(4, &people.jo, MONDAY - 200 * DAY),
    ];
    for share in shares {
        unexpected(stores.shares.create(share).await)?;
    }
    let version = NewVersion::new(
        people.content.clone(),
        people.ana.clone(),
        Timestamp::from_secs(MONDAY - DAY),
    );
    unexpected(stores.shares.publish(&id(1), version).await)?;
    let grants = [
        (
            Grantee::Everyone {
                audience: Audience::Admitted,
            },
            1,
        ),
        (
            Grantee::Person {
                id: people.jo.clone(),
                role: Role::Reader,
            },
            2,
        ),
    ];
    for (grantee, share) in grants {
        let write = GrantWrite::new(
            id(share),
            grantee,
            None,
            Granter::Owner(people.ana.clone()),
            Timestamp::from_secs(MONDAY - DAY),
        );
        unexpected(stores.grants.grant(write).await)?;
    }
    unexpected(
        stores
            .comments
            .add(people.comment(11, 1, None, MONDAY - DAY)?)
            .await,
    )?;
    unexpected(
        stores
            .comments
            .add(people.comment(12, 1, Some(11), MONDAY - DAY)?)
            .await,
    )?;
    unexpected(
        stores
            .comments
            .add(people.comment(13, 2, None, MONDAY - DAY)?)
            .await,
    )?;
    let deleted = CommentId::from_random([13; 16]);
    unexpected(
        stores
            .comments
            .delete(&deleted, Timestamp::from_secs(MONDAY))
            .await,
    )?;
    for (response, flare) in [(3, 1), (3, 2), (4, 1)] {
        let link = NewLink::new(
            id(response),
            id(flare),
            ShareVersion::first(),
            Timestamp::from_secs(MONDAY + 20),
        );
        unexpected(stores.responses.link(link).await)?;
    }
    let active = people.team("design")?;
    let leaving = people.team("ops")?;
    unexpected(stores.teams.create(&active).await)?;
    unexpected(stores.teams.create(&leaving).await)?;
    unexpected(stores.teams.mark_deleting(leaving.name()).await)?;
    Ok(())
}

/// Each count equals what the seeded stores hold: 4 documents, 5
/// versions, 2 sharers, 1 shared with everyone, 2 comments, 2 responses
/// and 1 team. The last complete week, whose Sunday ends at 23:59:59 UTC,
/// holds Ana's two shares and counts her once; no other week holds one.
///
/// # Errors
///
/// Returns [`Clause::EachUsageCountMatchesTheStores`] otherwise.
pub async fn each_count_matches_the_seeded_stores<S, G, C, R, T, U>(
    stores: &UsageStores<'_, S, G, C, R, T, U>,
    people: &UsageFixture,
) -> Result<(), Violation>
where
    S: ShareStore,
    G: GrantStore,
    C: CommentStore,
    R: ResponseStore,
    T: TeamStore,
    U: UsageCounts,
{
    seed(stores, people).await?;
    let usage = unexpected(stores.usage.count(&weeks(), &ample()).await)?;
    let totals = (
        usage.documents,
        usage.versions,
        usage.sharers,
        usage.everyone,
        usage.comments,
        usage.responses,
        usage.teams,
    );
    let per_week: Vec<(u64, u64)> = usage
        .weeks
        .iter()
        .map(|week| (week.documents, week.sharers))
        .collect();
    let mut wanted = vec![(0, 0); 12];
    if let Some(last) = wanted.last_mut() {
        *last = (2, 1);
    }
    let starts_right =
        usage.weeks.last().map(|week| week.start.as_secs()) == Some(MONDAY - 7 * DAY);
    ensure(
        totals == (4, 5, 2, 1, 2, 2, 1) && per_week == wanted && starts_right,
        Clause::EachUsageCountMatchesTheStores,
        || format!("{usage:?}"),
    )
}

/// Empty stores count zero everywhere and give twelve empty weeks.
///
/// # Errors
///
/// Returns [`Clause::EmptyStoresCountZero`] otherwise.
pub async fn empty_stores_count_zero<S, G, C, R, T, U: UsageCounts>(
    stores: &UsageStores<'_, S, G, C, R, T, U>,
    _people: &UsageFixture,
) -> Result<(), Violation> {
    let usage = unexpected(stores.usage.count(&weeks(), &ample()).await)?;
    ensure(is_empty(&usage), Clause::EmptyStoresCountZero, || {
        format!("{usage:?}")
    })
}

fn is_empty(usage: &Usage) -> bool {
    let totals = [
        usage.documents,
        usage.versions,
        usage.sharers,
        usage.everyone,
        usage.comments,
        usage.responses,
        usage.teams,
    ];
    totals.iter().all(|count| *count == 0)
        && usage.weeks.len() == 12
        && usage
            .weeks
            .iter()
            .all(|week| week.documents == 0 && week.sharers == 0)
}

/// A count whose deadline has passed fails with the deadline, and one
/// whose item cap is smaller than the stores fails with the cap. Neither
/// returns a number.
///
/// # Errors
///
/// Returns [`Clause::ACountPastItsBudgetFails`] otherwise.
pub async fn a_count_past_its_budget_fails<S, G, C, R, T, U>(
    stores: &UsageStores<'_, S, G, C, R, T, U>,
    people: &UsageFixture,
) -> Result<(), Violation>
where
    S: ShareStore,
    G: GrantStore,
    C: CommentStore,
    R: ResponseStore,
    T: TeamStore,
    U: UsageCounts,
{
    seed(stores, people).await?;
    let late = Budget::new(crate::clock::instant(), 1_000_000);
    let deadline = stores.usage.count(&weeks(), &late).await;
    let small = Budget::new(crate::clock::instant() + Duration::from_secs(60), 3);
    let capped = stores.usage.count(&weeks(), &small).await;
    ensure(
        deadline == Err(UsageError::Deadline) && capped == Err(UsageError::TooManyItems),
        Clause::ACountPastItsBudgetFails,
        || format!("deadline {deadline:?}, cap {capped:?}"),
    )
}

/// A count reads every share of a store whose items fill more than one
/// page of a paginated read: eight shares of about 250 KB each.
///
/// # Errors
///
/// Returns [`Clause::ACountReadsEveryPage`] otherwise.
pub async fn a_count_reads_every_share_of_a_large_store<S, G, C, R, T, U>(
    stores: &UsageStores<'_, S, G, C, R, T, U>,
    people: &UsageFixture,
) -> Result<(), Violation>
where
    S: ShareStore,
    U: UsageCounts,
{
    let text = format!("# Large\n\n{}\n", "word ".repeat(50_000));
    let content = ShareContent::Document(fixture(DocumentText::try_from(text.as_str()))?);
    for tag in 1..=8_u8 {
        let share = NewShare::new(
            id(tag),
            people.ana.clone(),
            people.title.clone(),
            content.clone(),
            Timestamp::from_secs(MONDAY - 3_600),
        );
        unexpected(stores.shares.create(share).await)?;
    }
    let usage = unexpected(stores.usage.count(&weeks(), &ample()).await)?;
    let last = usage.weeks.last().map(|week| week.documents);
    ensure(
        (usage.documents, usage.versions, usage.sharers) == (8, 8, 1) && last == Some(8),
        Clause::ACountReadsEveryPage,
        || format!("{usage:?}"),
    )
}
