//! The clauses about group grants: a grant to a group keeps the audience it
//! was written with, a grant to a team keeps the directory id it was
//! written with, and a revoke that names a directory id ends only a grant
//! that records it.

use super::{GrantFixture, share, write, write_to};
use crate::contract::{Clause, Violation, ensure, fixture, unexpected};
use crate::{
    Audience, DirectoryTeamId, GrantRevoke, GrantStore, GrantStoreError, Grantee, Group, Reader,
    Revoker, Role, TeamName,
};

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
    let everyone = Reader::Group(Group::Everyone);
    let grantee = Grantee::Everyone {
        audience: audience.clone(),
    };
    let written = write_to(shared, grantee, contract_fixture.by_owner(), 5);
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
    let name = fixture(TeamName::try_from("design"))?;
    let team = Reader::Group(Group::Team(name.clone()));
    let team_id = fixture(DirectoryTeamId::try_from("03x8tuzt3hqdv5p"))?;
    let by = contract_fixture.by_owner();
    let grantee = Grantee::Team {
        name,
        id: Some(team_id.clone()),
    };
    let written = write_to(&shared, grantee, by.clone(), 5);
    unexpected(store.grant(written).await)?;
    let person = contract_fixture.bob.clone();
    unexpected(
        store
            .grant(write(&shared, &person, Role::Reader, None, by.clone(), 6))
            .await,
    )?;
    let audience = fixture(Audience::try_from("example.com"))?;
    let written = write_to(&shared, Grantee::Everyone { audience }, by, 7);
    unexpected(store.grant(written).await)?;
    let read = unexpected(store.get(&shared, &team).await)?;
    let kept = read.as_ref().and_then(|grant| grant.team_id());
    ensure(kept == Some(&team_id), clause, || format!("get {read:?}"))?;
    let listed = unexpected(store.of_share(&shared).await)?;
    for grant in &listed {
        let wanted = (grant.reader() == team).then_some(&team_id);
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

/// A revoke that names a directory id leaves a grant that records another
/// id or none and answers `Changed` with its role, and ends one that
/// records it.
///
/// # Errors
///
/// Returns a [`Violation`] of
/// [`Clause::ARevokeNamingATeamIdLeavesAGrantWithAnotherId`].
pub async fn a_revoke_naming_a_team_id_leaves_a_grant_with_another_id<G: GrantStore>(
    store: &G,
    contract_fixture: &GrantFixture,
) -> Result<(), Violation> {
    let clause = Clause::ARevokeNamingATeamIdLeavesAGrantWithAnotherId;
    let shared = share(10, 2);
    let name = fixture(TeamName::try_from("design"))?;
    let team = Reader::Group(Group::Team(name.clone()));
    let held_id = fixture(DirectoryTeamId::try_from("g-new"))?;
    let other_id = fixture(DirectoryTeamId::try_from("g-design"))?;
    let team_grant = |id: Option<DirectoryTeamId>| Grantee::Team {
        name: name.clone(),
        id,
    };
    let written = write_to(
        &shared,
        team_grant(Some(held_id.clone())),
        contract_fixture.by_owner(),
        5,
    );
    unexpected(store.grant(written).await)?;
    let named = |id: &DirectoryTeamId| {
        GrantRevoke::new(shared.clone(), team.clone(), Role::Reader, Revoker::Grantee)
            .with_team_id(Some(id.clone()))
    };
    let answer = store.revoke(named(&other_id)).await;
    let changed = Err(GrantStoreError::Changed {
        current: Some(Role::Reader),
    });
    ensure(answer == changed, clause, || {
        format!("other id: {answer:?}")
    })?;
    let read = unexpected(store.get(&shared, &team).await)?;
    let kept = read.as_ref().and_then(|grant| grant.team_id());
    ensure(kept == Some(&held_id), clause, || format!("get {read:?}"))?;
    let answer = store.revoke(named(&held_id)).await;
    ensure(answer == Ok(()), clause, || format!("same id: {answer:?}"))?;
    let read = unexpected(store.get(&shared, &team).await)?;
    ensure(read.is_none(), clause, || format!("after revoke {read:?}"))?;
    let written = write_to(&shared, team_grant(None), contract_fixture.by_owner(), 6);
    unexpected(store.grant(written).await)?;
    let answer = store.revoke(named(&held_id)).await;
    ensure(answer == changed, clause, || format!("no id: {answer:?}"))?;
    let read = unexpected(store.get(&shared, &team).await)?;
    ensure(read.is_some(), clause, || format!("no id kept {read:?}"))
}
