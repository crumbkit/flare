//! The clauses about group grants: a grant to a group keeps the audience it
//! was written with, and a grant to a team keeps the directory id it was
//! written with.

use super::{GrantFixture, share, write};
use crate::contract::{Clause, Violation, ensure, fixture, unexpected};
use crate::{Audience, DirectoryTeamId, GrantStore, Group, Role, TeamName};

/// A group grant reads back with its audience from every read.
///
/// # Errors
///
/// Returns a [`Violation`] of [`Clause::AGroupGrantKeepsItsAudience`].
pub async fn a_group_grant_keeps_its_audience<G: GrantStore>(
    store: &G,
    contract_fixture: &GrantFixture,
) -> Result<(), Violation> {
    // Each audience is written on its own share, so `signed-in`, which no
    // domain spells, round-trips through the grant item and the listing
    // entry beside a domain and `admitted`.
    for (number, text) in [(1, "example.com"), (2, "admitted"), (3, "signed-in")] {
        let audience = fixture(Audience::try_from(text))?;
        kept_audience(store, contract_fixture, &share(9, number), &audience).await?;
    }
    Ok(())
}

/// Writes an everyone grant on `shared` with `audience` and checks that
/// every read keeps it.
async fn kept_audience<G: GrantStore>(
    store: &G,
    contract_fixture: &GrantFixture,
    shared: &crate::ShareId,
    audience: &Audience,
) -> Result<(), Violation> {
    let everyone = Group::Everyone.principal_id();
    let written = write(
        shared,
        &everyone,
        Role::Reader,
        None,
        contract_fixture.by_owner(),
        5,
    )
    .with_audience(Some(audience.clone()));
    unexpected(store.grant(written).await)?;
    let clause = Clause::AGroupGrantKeepsItsAudience;
    let read = unexpected(store.get(shared, &everyone).await)?;
    let kept = read.as_ref().and_then(|grant| grant.audience());
    ensure(kept == Some(audience), clause, || format!("get {read:?}"))?;
    let listed = unexpected(store.of_share(shared).await)?;
    let kept = listed.first().and_then(|grant| grant.audience());
    ensure(kept == Some(audience), clause, || {
        format!("of_share {listed:?}")
    })?;
    let granted = unexpected(store.granted_to(&everyone).await)?;
    let kept = granted
        .items()
        .iter()
        .find(|grant| grant.share() == shared)
        .and_then(|grant| grant.audience());
    ensure(kept == Some(audience), clause, || {
        format!("granted_to {:?}", granted.items())
    })
}

/// A team grant reads back with its directory id from every read, and a
/// grant to a person or to everyone reads back with none.
///
/// # Errors
///
/// Returns a [`Violation`] of [`Clause::ATeamGrantKeepsItsDirectoryId`].
pub async fn a_team_grant_keeps_its_directory_id<G: GrantStore>(
    store: &G,
    contract_fixture: &GrantFixture,
) -> Result<(), Violation> {
    let clause = Clause::ATeamGrantKeepsItsDirectoryId;
    let shared = share(10, 1);
    let team = Group::Team(fixture(TeamName::try_from("design"))?).principal_id();
    let team_id = fixture(DirectoryTeamId::try_from("03x8tuzt3hqdv5p"))?;
    let by = contract_fixture.by_owner();
    let written = write(&shared, &team, Role::Reader, None, by.clone(), 5)
        .with_team_id(Some(team_id.clone()));
    unexpected(store.grant(written).await)?;
    let person = contract_fixture.bob.clone();
    unexpected(
        store
            .grant(write(&shared, &person, Role::Reader, None, by.clone(), 6))
            .await,
    )?;
    let everyone = Group::Everyone.principal_id();
    let audience = fixture(Audience::try_from("example.com"))?;
    let written =
        write(&shared, &everyone, Role::Reader, None, by, 7).with_audience(Some(audience));
    unexpected(store.grant(written).await)?;
    let read = unexpected(store.get(&shared, &team).await)?;
    let kept = read.as_ref().and_then(|grant| grant.team_id());
    ensure(kept == Some(&team_id), clause, || format!("get {read:?}"))?;
    let listed = unexpected(store.of_share(&shared).await)?;
    for grant in &listed {
        let wanted = (grant.grantee() == &team).then_some(&team_id);
        ensure(grant.team_id() == wanted, clause, || {
            format!("of_share {listed:?}")
        })?;
    }
    let granted = unexpected(store.granted_to(&team).await)?;
    let kept = granted
        .items()
        .iter()
        .find(|grant| grant.share() == &shared)
        .and_then(|grant| grant.team_id());
    ensure(kept == Some(&team_id), clause, || {
        format!("granted_to {:?}", granted.items())
    })
}
