//! A seen mark whose answer is lost settles by reading the marker: it
//! answers the marker held when that covers the mark, and unavailable when
//! the marker does not cover it and the requests never arrive. A mark that
//! the marker already covers writes nothing, so it answers the marker even
//! when no request would arrive.
//!
//! `Fault::LoseEveryAnswer` sends each request and then reports its answer
//! as lost. `Fault::DropEveryRequest` reports the same without sending.
#![cfg(test)]
#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "BASE-5: test code"))]

#[path = "support/stand_in.rs"]
#[expect(
    clippy::missing_panics_doc,
    reason = "the stand-in support is test support: it panics on a broken fixture"
)]
pub mod stand_in;

#[path = "support/created.rs"]
pub mod created;

use flare_aws::{Fault, Stores};
use flare_core::{
    PersonId, Position, SeenMark, SeenStore, SeenStoreError, ShareId, ShareVersion, Timestamp,
};
use stand_in::{endpoints, fresh_config};

/// A store with no fault and one with `fault`, on the same new table.
async fn pair(fault: Fault) -> (Stores, Stores) {
    let config = fresh_config().await;
    let healthy = Stores::connect_at(&config, &endpoints());
    let faulty = Stores::connect_at_with_fault(&config, &endpoints(), fault);
    created::create(&healthy, &[&flare()]).await;
    (healthy, faulty)
}

fn reader() -> PersonId {
    PersonId::try_from("ana@x.com").unwrap()
}

fn flare() -> ShareId {
    ShareId::from_random([1; 16])
}

fn mark(position: u64, version: u32, at: u64) -> SeenMark {
    SeenMark::new(
        Position::new(position),
        ShareVersion::try_from(version).unwrap(),
        Timestamp::from_secs(at),
    )
}

async fn held(stores: &Stores) -> Option<SeenMark> {
    let read = stores.seen.get_many(&reader(), &[flare()]).await.unwrap();
    read.into_iter().next().flatten()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_first_mark_whose_answer_is_lost_answers_the_marker_it_wrote() {
    let (healthy, faulty) = pair(Fault::LoseEveryAnswer).await;
    let written = mark(7, 2, 100);
    assert_eq!(
        faulty.seen.mark(&reader(), &flare(), written).await,
        Ok(written)
    );
    assert_eq!(held(&healthy).await, Some(written));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_raising_mark_whose_answer_is_lost_answers_the_merged_marker() {
    let (healthy, faulty) = pair(Fault::LoseEveryAnswer).await;
    healthy
        .seen
        .mark(&reader(), &flare(), mark(9, 1, 100))
        .await
        .unwrap();
    let merged = mark(9, 3, 200);
    assert_eq!(
        faulty.seen.mark(&reader(), &flare(), mark(4, 3, 200)).await,
        Ok(merged)
    );
    assert_eq!(held(&healthy).await, Some(merged));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mark_whose_requests_never_arrive_answers_unavailable_and_keeps_the_old_marker() {
    let (healthy, faulty) = pair(Fault::DropEveryRequest).await;
    let old = mark(3, 1, 100);
    healthy.seen.mark(&reader(), &flare(), old).await.unwrap();
    assert_eq!(
        faulty.seen.mark(&reader(), &flare(), mark(8, 2, 200)).await,
        Err(SeenStoreError::Unavailable)
    );
    assert_eq!(held(&healthy).await, Some(old));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mark_the_marker_already_covers_answers_the_marker_and_sends_no_write() {
    let (healthy, faulty) = pair(Fault::DropEveryRequest).await;
    let old = mark(8, 2, 100);
    healthy.seen.mark(&reader(), &flare(), old).await.unwrap();
    assert_eq!(
        faulty.seen.mark(&reader(), &flare(), mark(5, 1, 200)).await,
        Ok(old)
    );
    assert_eq!(held(&healthy).await, Some(old));
}
