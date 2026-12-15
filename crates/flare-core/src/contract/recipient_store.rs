//! The [`RecipientStore`] contract suite. Every function writes the
//! entries it needs, so the caller passes a new, empty store. Each
//! function runs with the people that its fixture's [`People`] names, so a
//! store is checked with addresses and with usernames.

use super::{Clause, People, Violation, ensure, unexpected};
use crate::{MAX_RECIPIENTS, PastRecipient, Person, PrincipalId, RecipientStore, Timestamp};

/// The granters and recipients that the suite uses.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct RecipientFixture {
    people: People,
    ana: PrincipalId,
    jo: PrincipalId,
}

impl RecipientFixture {
    /// The fixture with people named by address.
    ///
    /// # Errors
    ///
    /// Returns a [`Violation`] if a constant of the fixture is refused by
    /// its type, which means this crate is broken.
    pub fn standard() -> Result<Self, Violation> {
        Self::of(People::Emails)
    }

    /// The fixture whose people are of `people`.
    ///
    /// # Errors
    ///
    /// Returns a [`Violation`] if a constant of the fixture is refused by
    /// its type, which means this crate is broken.
    pub fn of(people: People) -> Result<Self, Violation> {
        Ok(Self {
            people,
            ana: people.id("ana")?,
            jo: people.id("jo")?,
        })
    }

    fn person(&self, stem: &str) -> Result<Person, Violation> {
        self.people.person(stem)
    }

    /// The `index`th of many recipients, such as `r007`.
    fn numbered(&self, index: usize) -> Result<Person, Violation> {
        self.person(&format!("r{index:03}"))
    }
}

/// Whether `list` names exactly `expected`, each with its time and count.
fn names(list: &[PastRecipient], expected: &[(&Person, u64, u32)]) -> bool {
    list.len() == expected.len()
        && list
            .iter()
            .zip(expected)
            .all(|(entry, (person, at, shares))| {
                &&entry.person == person
                    && entry.last_shared == Timestamp::from_secs(*at)
                    && entry.shares == *shares
            })
}

/// A granter with no records has an empty list, and a record reads back
/// shared with once at its time.
///
/// # Errors
///
/// Returns [`Clause::ARecordReadsBack`] otherwise.
pub async fn a_record_reads_back<V: RecipientStore>(
    store: &V,
    contract_fixture: &RecipientFixture,
) -> Result<(), Violation> {
    let ben = contract_fixture.person("ben")?;
    let before = unexpected(store.list(&contract_fixture.ana).await)?;
    unexpected(
        store
            .record(&contract_fixture.ana, &ben, Timestamp::from_secs(100))
            .await,
    )?;
    let after = unexpected(store.list(&contract_fixture.ana).await)?;
    ensure(
        before.is_empty() && names(&after, &[(&ben, 100, 1)]),
        Clause::ARecordReadsBack,
        || format!("{before:?}, {after:?}"),
    )
}

/// A second record of one person adds a share and moves `last_shared` to
/// the later time, and a record at an earlier time adds a share and keeps
/// the time.
///
/// # Errors
///
/// Returns [`Clause::ARepeatAddsAShare`] otherwise.
pub async fn a_repeat_adds_a_share<V: RecipientStore>(
    store: &V,
    contract_fixture: &RecipientFixture,
) -> Result<(), Violation> {
    let ben = contract_fixture.person("ben")?;
    let granter = &contract_fixture.ana;
    unexpected(store.record(granter, &ben, Timestamp::from_secs(100)).await)?;
    unexpected(store.record(granter, &ben, Timestamp::from_secs(300)).await)?;
    let later = unexpected(store.list(granter).await)?;
    unexpected(store.record(granter, &ben, Timestamp::from_secs(200)).await)?;
    let earlier = unexpected(store.list(granter).await)?;
    ensure(
        names(&later, &[(&ben, 300, 2)]) && names(&earlier, &[(&ben, 300, 3)]),
        Clause::ARepeatAddsAShare,
        || format!("{later:?}, {earlier:?}"),
    )
}

/// A list answers most recently shared first, then most shared, then by
/// identifier.
///
/// # Errors
///
/// Returns [`Clause::AListIsMostRecentFirst`] otherwise.
pub async fn a_list_is_most_recent_first<V: RecipientStore>(
    store: &V,
    contract_fixture: &RecipientFixture,
) -> Result<(), Violation> {
    let granter = &contract_fixture.ana;
    let (amy, ben, cal, dee) = (
        contract_fixture.person("amy")?,
        contract_fixture.person("ben")?,
        contract_fixture.person("cal")?,
        contract_fixture.person("dee")?,
    );
    for (person, at) in [
        (&dee, 50),
        (&cal, 200),
        (&amy, 200),
        (&ben, 200),
        (&ben, 100),
    ] {
        unexpected(
            store
                .record(granter, person, Timestamp::from_secs(at))
                .await,
        )?;
    }
    let list = unexpected(store.list(granter).await)?;
    ensure(
        names(
            &list,
            &[
                (&ben, 200, 2),
                (&amy, 200, 1),
                (&cal, 200, 1),
                (&dee, 50, 1),
            ],
        ),
        Clause::AListIsMostRecentFirst,
        || format!("{list:?}"),
    )
}

/// A record of a new person into a list that holds
/// [`MAX_RECIPIENTS`] removes the least recently shared and keeps the
/// limit, and a record of a person already listed removes no one.
///
/// # Errors
///
/// Returns [`Clause::AFullListDropsTheLeastRecent`] otherwise.
pub async fn a_full_list_drops_the_least_recent<V: RecipientStore>(
    store: &V,
    contract_fixture: &RecipientFixture,
) -> Result<(), Violation> {
    let granter = &contract_fixture.ana;
    for index in 0..MAX_RECIPIENTS {
        let person = contract_fixture.numbered(index)?;
        let at = 1_000 + u64::try_from(index).unwrap_or(u64::MAX);
        unexpected(
            store
                .record(granter, &person, Timestamp::from_secs(at))
                .await,
        )?;
    }
    let oldest = contract_fixture.numbered(0)?;
    let second = contract_fixture.numbered(1)?;
    unexpected(
        store
            .record(granter, &second, Timestamp::from_secs(5_000))
            .await,
    )?;
    let repeated = unexpected(store.list(granter).await)?;
    let newcomer = contract_fixture.person("newcomer")?;
    unexpected(
        store
            .record(granter, &newcomer, Timestamp::from_secs(6_000))
            .await,
    )?;
    let full = unexpected(store.list(granter).await)?;
    let holds =
        |list: &[PastRecipient], person: &Person| list.iter().any(|entry| &entry.person == person);
    ensure(
        repeated.len() == MAX_RECIPIENTS
            && holds(&repeated, &oldest)
            && full.len() == MAX_RECIPIENTS
            && !holds(&full, &oldest)
            && holds(&full, &second)
            && full.first().is_some_and(|entry| entry.person == newcomer),
        Clause::AFullListDropsTheLeastRecent,
        || {
            format!(
                "{} after the repeat, {} after the newcomer",
                repeated.len(),
                full.len()
            )
        },
    )
}

/// A forget removes one person and answers true, a second forget answers
/// false, and the rest of the list stays.
///
/// # Errors
///
/// Returns [`Clause::AForgetRemovesOnePerson`] otherwise.
pub async fn a_forget_removes_one_person<V: RecipientStore>(
    store: &V,
    contract_fixture: &RecipientFixture,
) -> Result<(), Violation> {
    let granter = &contract_fixture.ana;
    let (ben, cal) = (
        contract_fixture.person("ben")?,
        contract_fixture.person("cal")?,
    );
    unexpected(store.record(granter, &ben, Timestamp::from_secs(100)).await)?;
    unexpected(store.record(granter, &cal, Timestamp::from_secs(200)).await)?;
    let first = unexpected(store.forget(granter, &ben).await)?;
    let second = unexpected(store.forget(granter, &ben).await)?;
    let nobody = unexpected(store.forget(&contract_fixture.jo, &cal).await)?;
    let list = unexpected(store.list(granter).await)?;
    ensure(
        first && !second && !nobody && names(&list, &[(&cal, 200, 1)]),
        Clause::AForgetRemovesOnePerson,
        || format!("{first}, {second}, {nobody}, {list:?}"),
    )
}

/// One granter's records never show in another granter's list.
///
/// # Errors
///
/// Returns [`Clause::RecipientListsAreKeptApart`] otherwise.
pub async fn recipient_lists_are_kept_apart<V: RecipientStore>(
    store: &V,
    contract_fixture: &RecipientFixture,
) -> Result<(), Violation> {
    let (ben, cal) = (
        contract_fixture.person("ben")?,
        contract_fixture.person("cal")?,
    );
    unexpected(
        store
            .record(&contract_fixture.ana, &ben, Timestamp::from_secs(100))
            .await,
    )?;
    unexpected(
        store
            .record(&contract_fixture.jo, &cal, Timestamp::from_secs(200))
            .await,
    )?;
    let ana = unexpected(store.list(&contract_fixture.ana).await)?;
    let jo = unexpected(store.list(&contract_fixture.jo).await)?;
    ensure(
        names(&ana, &[(&ben, 100, 1)]) && names(&jo, &[(&cal, 200, 1)]),
        Clause::RecipientListsAreKeptApart,
        || format!("{ana:?}, {jo:?}"),
    )
}
