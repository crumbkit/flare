//! The [`SeenStore`] contract suite. Every function writes the markers it
//! needs, so the caller passes a new, empty store.

use super::{Clause, RunTogether, Violation, ensure, fixture, unexpected};
use crate::{
    MAX_SEEN_BATCH, Position, PrincipalId, SeenMark, SeenStore, ShareId, ShareVersion, Timestamp,
};

/// The readers that the suite uses.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct SeenFixture {
    ana: PrincipalId,
    jo: PrincipalId,
}

impl SeenFixture {
    /// The standard fixture.
    ///
    /// # Errors
    ///
    /// Returns a [`Violation`] if a constant of the fixture is refused by
    /// its type, which means this crate is broken.
    pub fn standard() -> Result<Self, Violation> {
        Ok(Self {
            ana: fixture(PrincipalId::try_from("ana@example.org"))?,
            jo: fixture(PrincipalId::try_from("jo@example.org"))?,
        })
    }
}

fn flare(tag: u16) -> ShareId {
    let [high, low] = tag.to_be_bytes();
    let mut bytes = [7; 16];
    bytes[0] = high;
    bytes[1] = low;
    ShareId::from_random(bytes)
}

fn mark(position: u64, version: u32, at: u64) -> Result<SeenMark, Violation> {
    Ok(SeenMark::new(
        Position::new(position),
        fixture(ShareVersion::try_from(version))?,
        Timestamp::from_secs(at),
    ))
}

/// A flare never marked has no marker, and a mark makes the marker and
/// reads back.
///
/// # Errors
///
/// Returns [`Clause::AMarkReadsBack`] otherwise.
pub async fn a_mark_reads_back<V: SeenStore>(
    store: &V,
    contract_fixture: &SeenFixture,
) -> Result<(), Violation> {
    let before = unexpected(store.get_many(&contract_fixture.ana, &[flare(1)]).await)?;
    let written = mark(7, 2, 100)?;
    let held = unexpected(store.mark(&contract_fixture.ana, &flare(1), written).await)?;
    let after = unexpected(
        store
            .get_many(&contract_fixture.ana, &[flare(1), flare(2)])
            .await,
    )?;
    ensure(
        before == [None] && held == written && after == [Some(written), None],
        Clause::AMarkReadsBack,
        || format!("{before:?}, {held:?}, {after:?}"),
    )
}

/// A mark at or below the marker changes nothing, and a mark that raises
/// the position or the version keeps the larger of each.
///
/// # Errors
///
/// Returns [`Clause::AMarkerNeverMovesBack`] otherwise.
pub async fn a_marker_never_moves_back<V: SeenStore>(
    store: &V,
    contract_fixture: &SeenFixture,
) -> Result<(), Violation> {
    let reader = &contract_fixture.ana;
    unexpected(store.mark(reader, &flare(1), mark(9, 3, 100)?).await)?;
    let lower = unexpected(store.mark(reader, &flare(1), mark(4, 1, 200)?).await)?;
    let position = unexpected(store.mark(reader, &flare(1), mark(12, 2, 300)?).await)?;
    let version = unexpected(store.mark(reader, &flare(1), mark(5, 6, 400)?).await)?;
    let held = unexpected(store.get_many(reader, &[flare(1)]).await)?;
    ensure(
        lower == mark(9, 3, 100)?
            && position == mark(12, 3, 300)?
            && version == mark(12, 6, 400)?
            && held == [Some(mark(12, 6, 400)?)],
        Clause::AMarkerNeverMovesBack,
        || format!("{lower:?}, {position:?}, {version:?}, {held:?}"),
    )
}

/// Markers of two readers or of two flares do not meet.
///
/// # Errors
///
/// Returns [`Clause::MarkersAreKeptApart`] otherwise.
pub async fn markers_are_kept_apart<V: SeenStore>(
    store: &V,
    contract_fixture: &SeenFixture,
) -> Result<(), Violation> {
    unexpected(
        store
            .mark(&contract_fixture.ana, &flare(1), mark(3, 1, 100)?)
            .await,
    )?;
    unexpected(
        store
            .mark(&contract_fixture.jo, &flare(1), mark(5, 2, 100)?)
            .await,
    )?;
    let ana = unexpected(
        store
            .get_many(&contract_fixture.ana, &[flare(1), flare(2)])
            .await,
    )?;
    let jo = unexpected(store.get_many(&contract_fixture.jo, &[flare(1)]).await)?;
    ensure(
        ana == [Some(mark(3, 1, 100)?), None] && jo == [Some(mark(5, 2, 100)?)],
        Clause::MarkersAreKeptApart,
        || format!("{ana:?}, {jo:?}"),
    )
}

/// A read of more flares than one batch holds answers one marker or none
/// for each flare, in the order asked, across every batch.
///
/// # Errors
///
/// Returns [`Clause::AReadOfManyFlaresAnswersEachInOrder`] otherwise.
pub async fn a_read_of_many_flares_answers_each_in_order<V: SeenStore>(
    store: &V,
    contract_fixture: &SeenFixture,
) -> Result<(), Violation> {
    let reader = &contract_fixture.ana;
    let count = u16::try_from(MAX_SEEN_BATCH * 2 + 5).unwrap_or(u16::MAX);
    let flares: Vec<ShareId> = (0..count).map(flare).collect();
    let mut expected = Vec::with_capacity(flares.len());
    for (index, one) in (0_u64..).zip(&flares) {
        if index % 3 == 0 {
            let written = mark(index + 1, 1, 100)?;
            unexpected(store.mark(reader, one, written).await)?;
            expected.push(Some(written));
        } else {
            expected.push(None);
        }
    }
    let mut reversed = flares.clone();
    reversed.reverse();
    let read = unexpected(store.get_many(reader, &flares).await)?;
    let backwards = unexpected(store.get_many(reader, &reversed).await)?;
    let mut expected_backwards = expected.clone();
    expected_backwards.reverse();
    ensure(
        read == expected && backwards == expected_backwards,
        Clause::AReadOfManyFlaresAnswersEachInOrder,
        || format!("read {} markers, {} backwards", read.len(), backwards.len()),
    )
}

/// Two marks of one marker that run together leave the larger position
/// and the larger version of both. The pair runs on eight flares, because
/// one run can miss a narrow race.
///
/// # Errors
///
/// Returns [`Clause::ConcurrentMarksKeepTheLargest`] otherwise.
pub async fn concurrent_marks_keep_the_largest<V: SeenStore>(
    store: &V,
    contract_fixture: &SeenFixture,
    runner: &impl RunTogether,
) -> Result<(), Violation> {
    let reader = &contract_fixture.ana;
    let one = mark(20, 1, 100)?;
    let two = mark(10, 4, 100)?;
    let largest = mark(20, 4, 100)?;
    for round in 1..=8 {
        let target = flare(round);
        let answers = runner
            .run_together(
                || store.mark(reader, &target, one),
                || store.mark(reader, &target, two),
            )
            .await;
        let (first, second) = unexpected(answers.ok_or("a concurrent mark panicked"))?;
        let (first, second) = (unexpected(first)?, unexpected(second)?);
        let held = unexpected(store.get_many(reader, std::slice::from_ref(&target)).await)?;
        let ended = held.first().copied().flatten();
        ensure(
            ended.is_some_and(|found| {
                found.position == largest.position && found.version == largest.version
            }) && first.covers(&one)
                && second.covers(&two),
            Clause::ConcurrentMarksKeepTheLargest,
            || format!("round {round}: {first:?}, {second:?}, {held:?}"),
        )?;
    }
    Ok(())
}
