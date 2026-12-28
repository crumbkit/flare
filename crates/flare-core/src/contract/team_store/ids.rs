//! The [`TeamStore`] contract clause about a team's id.

use super::{Clause, TeamFixture, Violation, ensure, unexpected};
use crate::{Team, TeamId, TeamStore};

/// The team's id as the store reads it.
async fn read_id<S: TeamStore>(
    store: &S,
    fixture: &TeamFixture,
) -> Result<Option<TeamId>, Violation> {
    let read = unexpected(store.get(&fixture.name).await)?;
    Ok(read.as_ref().and_then(Team::id).cloned())
}

/// A team created with an id reads it back after every change, and a team
/// created with none reads back with none.
///
/// # Errors
///
/// Returns a [`Violation`] of [`Clause::ATeamKeepsItsId`].
pub async fn a_team_keeps_its_id_through_every_change<S: TeamStore>(
    store: &S,
    fixture: &TeamFixture,
) -> Result<(), Violation> {
    let clause = Clause::ATeamKeepsItsId;
    let id = TeamId::from_random([9; 16]);
    let kept = Some(id.clone());
    unexpected(store.create(&fixture.team().with_id(kept.clone())).await)?;
    let mut steps = Vec::new();
    steps.push(("create", read_id(store, fixture).await?));
    unexpected(store.add(&fixture.name, &fixture.bob).await)?;
    steps.push(("add", read_id(store, fixture).await?));
    unexpected(store.remove(&fixture.name, &fixture.bob).await)?;
    unexpected(store.add(&fixture.name, &fixture.carol).await)?;
    steps.push(("remove", read_id(store, fixture).await?));
    let (name, owner, carol) = (&fixture.name, &fixture.owner, &fixture.carol);
    unexpected(store.transfer(name, owner, carol).await)?;
    steps.push(("transfer", read_id(store, fixture).await?));
    unexpected(store.mark_deleting(&fixture.name).await)?;
    steps.push(("mark deleting", read_id(store, fixture).await?));
    for (step, read) in steps {
        ensure(read == kept, clause, || format!("after {step}: {read:?}"))?;
    }
    for member in unexpected(store.members(&fixture.name).await)? {
        unexpected(store.remove(&fixture.name, &member).await)?;
    }
    unexpected(store.forget(&fixture.name).await)?;
    unexpected(store.create(&fixture.team()).await)?;
    let read = read_id(store, fixture).await?;
    ensure(read.is_none(), clause, || {
        format!("a team created with no id: {read:?}")
    })
}
