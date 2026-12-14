//! Runs the access request suite against `DynamoAccessRequests` on the
//! DynamoDB stand-in, and checks what only a durable table shows: a second
//! store on the same table sees every request, and an ask whose answer is
//! lost settles by reading the flare's item.
#![cfg(test)]

#[path = "support/stand_in.rs"]
#[expect(
    clippy::missing_panics_doc,
    reason = "the stand-in support is test support: it panics on a broken fixture"
)]
pub mod stand_in;

use flare_aws::{Fault, Stores};
use flare_core::contract::access_requests::{self, AccessFixture};
use flare_core::{
    AccessRequest, AccessRequests, AccessRequestsError, Asked, PrincipalId, ShareId, Timestamp,
};
use stand_in::{Joined, endpoints, fresh, fresh_config};

macro_rules! suite {
    ($($name:ident),* $(,)?) => {$(
        #[tokio::test(flavor = "multi_thread")]
        async fn $name() {
            let fixture = AccessFixture::standard().unwrap();
            let stores = fresh().await;
            access_requests::$name(&stores.access, &fixture).await.unwrap();
        }
    )*};
}

suite!(
    an_ask_reads_back,
    a_repeat_ask_writes_nothing,
    an_expired_request_is_gone,
    requests_are_kept_apart,
    a_list_holds_the_newest_hundred,
);

#[tokio::test(flavor = "multi_thread")]
async fn concurrent_asks_store_one_request() {
    let fixture = AccessFixture::standard().unwrap();
    let stores = fresh().await;
    access_requests::concurrent_asks_store_one_request(&stores.access, &fixture, &Joined)
        .await
        .unwrap();
}

fn request(asked: u64) -> AccessRequest {
    AccessRequest::new(
        ShareId::from_random([4; 16]),
        PrincipalId::try_from("ana@example.org").unwrap(),
        PrincipalId::try_from("jo@example.org").unwrap(),
        Timestamp::from_secs(asked),
    )
}

/// A store with no fault and one with `fault`, on the same new table.
async fn pair(fault: Fault) -> (Stores, Stores) {
    let config = fresh_config().await;
    let healthy = Stores::connect_at(&config, &endpoints());
    let faulty = Stores::connect_at_with_fault(&config, &endpoints(), fault);
    (healthy, faulty)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_store_on_the_table_sees_the_request() {
    let config = fresh_config().await;
    let one = Stores::connect_at(&config, &endpoints());
    let two = Stores::connect_at(&config, &endpoints());
    one.access.ask(request(100)).await.unwrap();
    let held = two
        .access
        .get(
            &request(100).flare,
            &request(100).requester,
            Timestamp::from_secs(101),
        )
        .await
        .unwrap();
    assert_eq!(held, Some(request(100)));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ask_whose_answer_is_lost_answers_sent_once_the_request_is_held() {
    let (healthy, faulty) = pair(Fault::LoseEveryAnswer).await;
    assert_eq!(
        faulty.access.ask(request(100)).await,
        Ok(Asked::Sent(request(100)))
    );
    let list = healthy
        .access
        .of_owner(&request(100).owner, Timestamp::from_secs(101))
        .await
        .unwrap();
    assert_eq!(list.items, [request(100)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ask_whose_request_never_arrives_is_unavailable_and_a_retry_stores_it_once() {
    let (healthy, faulty) = pair(Fault::DropEveryRequest).await;
    assert_eq!(
        faulty.access.ask(request(100)).await,
        Err(AccessRequestsError::Unavailable)
    );
    assert_eq!(
        healthy.access.ask(request(100)).await,
        Ok(Asked::Sent(request(100)))
    );
    assert_eq!(
        healthy.access.ask(request(150)).await,
        Ok(Asked::AlreadySent(request(100)))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_repeat_ask_answers_the_first_even_when_no_request_would_arrive() {
    let (healthy, faulty) = pair(Fault::DropEveryRequest).await;
    healthy.access.ask(request(100)).await.unwrap();
    assert_eq!(
        faulty.access.ask(request(150)).await,
        Ok(Asked::AlreadySent(request(100)))
    );
}

/// The request of `p<number>@example.org` for the flare `[9; 16]`, made at
/// second `1_000 + number`, so a higher number is newer and also sorts
/// later under the flare.
fn numbered(number: u64) -> AccessRequest {
    AccessRequest::new(
        ShareId::from_random([9; 16]),
        PrincipalId::try_from("ana@example.org").unwrap(),
        PrincipalId::try_from(format!("p{number:04}@example.org").as_str()).unwrap(),
        Timestamp::from_secs(1_000 + number),
    )
}

/// The requesters of `list`, as `p<number>`.
fn requesters(list: &flare_core::RequestList) -> Vec<String> {
    list.items
        .iter()
        .map(|request| {
            request
                .requester
                .as_str()
                .trim_end_matches("@example.org")
                .to_owned()
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn past_a_thousand_requests_on_one_flare_the_owner_lists_the_newest_hundred_and_the_flare_reads_its_first_thousand()
 {
    const COUNT: u64 = 1_200;
    let stores = std::sync::Arc::new(fresh().await);
    let mut asks = tokio::task::JoinSet::new();
    for first in (0..COUNT).step_by(50) {
        let stores = std::sync::Arc::clone(&stores);
        asks.spawn(async move {
            for number in first..first + 50 {
                assert_eq!(
                    stores.access.ask(numbered(number)).await,
                    Ok(Asked::Sent(numbered(number)))
                );
            }
        });
    }
    while let Some(done) = asks.join_next().await {
        done.unwrap();
    }
    let now = Timestamp::from_secs(1_000 + COUNT);

    // The owner's list reads 101 items newest first: the 100 newest and
    // one that says more exist.
    let owned = stores
        .access
        .of_owner(&numbered(0).owner, now)
        .await
        .unwrap();
    let newest: Vec<String> = (COUNT - 100..COUNT)
        .rev()
        .map(|n| format!("p{n:04}"))
        .collect();
    assert_eq!(requesters(&owned), newest);
    assert!(owned.more);

    // The flare's list, which the owner's reading page shows, reads the
    // first 1,000 items by requester and lists the newest 100 of those. So
    // with 1,200 people it shows p0900 to p0999, leaves out the 200 newer
    // requests of p1000 to p1199, and says more exist.
    let on_flare = stores
        .access
        .on_flare(&numbered(0).flare, now)
        .await
        .unwrap();
    let read: Vec<String> = (900..1_000).rev().map(|n| format!("p{n:04}")).collect();
    assert_eq!(requesters(&on_flare), read);
    assert!(on_flare.more);

    // Each request is still held one by one, the newest included.
    let last = numbered(COUNT - 1);
    assert_eq!(
        stores
            .access
            .get(&last.flare, &last.requester, now)
            .await
            .unwrap(),
        Some(last)
    );
}
