//! The clause of [`ResponseStore::latest_visible`]: one reader's entries on
//! one flare, newest first.

use super::{ResponseFixture, id};
use crate::contract::{Clause, Violation, ensure, fixture, unexpected};
use crate::{NewEntry, PrincipalId, Reader, ResponseStore};

/// A reader's newest list on a flare holds that reader's entries on that
/// flare, newest first, at most the limit, and none of another reader or
/// flare.
///
/// # Errors
///
/// Returns [`Clause::TheLatestEntriesListHoldsAReadersEntriesNewestFirst`]
/// otherwise.
pub async fn the_latest_entries_list_holds_a_readers_entries_newest_first<R: ResponseStore>(
    store: &R,
    contract_fixture: &ResponseFixture,
) -> Result<(), Violation> {
    let ana = Reader::Person(fixture(PrincipalId::try_from("ana@example.com"))?);
    let bo = Reader::Person(fixture(PrincipalId::try_from("bo@example.com"))?);
    let mut written = Vec::new();
    for response in 2..=4 {
        let link = unexpected(store.link(contract_fixture.link(response, 1, 30)).await)?;
        written.push(link.response.clone());
        unexpected(store.index(vec![NewEntry::new(ana.clone(), link)]).await)?;
    }
    let other_flare = unexpected(store.link(contract_fixture.link(5, 6, 30)).await)?;
    unexpected(
        store
            .index(vec![NewEntry::new(ana.clone(), other_flare)])
            .await,
    )?;
    let other_reader = unexpected(store.link(contract_fixture.link(7, 1, 30)).await)?;
    unexpected(
        store
            .index(vec![NewEntry::new(bo.clone(), other_reader)])
            .await,
    )?;
    let all = unexpected(store.latest_visible(&ana, &id(1), 10).await)?;
    let two = unexpected(store.latest_visible(&ana, &id(1), 2).await)?;
    let newest_first: Vec<_> = written.iter().rev().cloned().collect();
    let listed: Vec<_> = all.iter().map(|entry| entry.response.clone()).collect();
    let cut: Vec<_> = two.iter().map(|entry| entry.response.clone()).collect();
    let ordered = all
        .windows(2)
        .all(|pair| matches!(pair, [newer, older] if newer.position > older.position));
    ensure(
        listed == newest_first
            && ordered
            && cut == newest_first.get(..2).unwrap_or_default()
            && all.iter().all(|entry| entry.reader == ana),
        Clause::TheLatestEntriesListHoldsAReadersEntriesNewestFirst,
        || format!("all {all:?}, two {two:?}"),
    )
}
