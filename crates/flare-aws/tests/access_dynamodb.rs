//! Runs the access request suite against `DynamoAccessRequests` on the
//! DynamoDB stand-in, and checks what only a durable table shows: a second
//! store on the same table sees every request, and an ask whose answer is
//! lost settles by reading the flare's item.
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

use created::Created;
use flare_aws::{Fault, Stores};
use flare_core::contract::access_requests::{self, AccessFixture};
use flare_core::{
    AccessRequest, AccessRequests, AccessRequestsError, Asked, PersonId, ShareId, Timestamp,
};
use stand_in::{Joined, endpoints, fresh, fresh_config};

macro_rules! suite {
    ($($name:ident),* $(,)?) => {$(
        #[tokio::test(flavor = "multi_thread")]
        async fn $name() {
            let fixture = AccessFixture::standard().unwrap();
            let stores = fresh().await;
            let store = Created::new(&stores, &stores.access);
            access_requests::$name(&store, &fixture).await.unwrap();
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
    let store = Created::new(&stores, &stores.access);
    access_requests::concurrent_asks_store_one_request(&store, &fixture, &Joined)
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_daily_limit_holds() {
    let fixture = AccessFixture::standard().unwrap();
    let stores = fresh().await;
    let limited = stores.access.clone().with_day_limit(3);
    let store = Created::new(&stores, &limited);
    access_requests::the_daily_limit_holds(&store, &fixture, 3, &Joined)
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_days_count_expires_two_days_after_the_day_starts() {
    let config = fresh_config().await;
    let stores = Stores::connect_at(&config, &endpoints());
    created::create(&stores, &[&request(0).flare]).await;
    let day = 20_810;
    stores
        .access
        .ask(request(day * 86_400 + 5_000))
        .await
        .unwrap();
    let scanned = stand_in::dynamodb_client()
        .scan()
        .table_name(config.table().as_str())
        .send()
        .await
        .unwrap();
    let counts: Vec<(String, String, String, String)> = scanned
        .items()
        .iter()
        .filter_map(|item| {
            let pk = item.get("pk")?.as_s().ok()?.clone();
            pk.starts_with("ASKBY#").then_some(())?;
            Some((
                pk,
                item.get("sk")?.as_s().ok()?.clone(),
                item.get("n")?.as_n().ok()?.clone(),
                item.get(stand_in::TTL_ATTRIBUTE)?.as_n().ok()?.clone(),
            ))
        })
        .collect();
    assert_eq!(
        counts,
        [(
            "ASKBY#jo@example.org".to_owned(),
            "D#20261223".to_owned(),
            "1".to_owned(),
            ((day + 2) * 86_400).to_string(),
        )]
    );
}

fn request(asked: u64) -> AccessRequest {
    AccessRequest::new(
        ShareId::from_random([4; 16]),
        PersonId::try_from("ana@example.org").unwrap(),
        PersonId::try_from("jo@example.org").unwrap(),
        Timestamp::from_secs(asked),
    )
}

/// A store with no fault and one with `fault`, on the same new table.
async fn pair(fault: Fault) -> (Stores, Stores) {
    let config = fresh_config().await;
    let healthy = Stores::connect_at(&config, &endpoints());
    let faulty = Stores::connect_at_with_fault(&config, &endpoints(), fault);
    created::create(&healthy, &[&request(0).flare]).await;
    (healthy, faulty)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_store_on_the_table_sees_the_request() {
    let config = fresh_config().await;
    let one = Stores::connect_at(&config, &endpoints());
    let two = Stores::connect_at(&config, &endpoints());
    created::create(&one, &[&request(0).flare]).await;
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
        PersonId::try_from("ana@example.org").unwrap(),
        PersonId::try_from(format!("p{number:04}@example.org").as_str()).unwrap(),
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

/// The request of `p<number>@example.org` for the flare `[8; 16]` of the
/// same owner, made at second `100_000 + number`, so it is newer than every
/// request of [`numbered`].
fn elsewhere(number: u64) -> AccessRequest {
    AccessRequest::new(
        ShareId::from_random([8; 16]),
        PersonId::try_from("ana@example.org").unwrap(),
        PersonId::try_from(format!("p{number:04}@example.org").as_str()).unwrap(),
        Timestamp::from_secs(100_000 + number),
    )
}

/// Asks every request of `requests` on `stores`, 24 at a time.
async fn ask_all(stores: &std::sync::Arc<Stores>, requests: Vec<AccessRequest>) {
    let mut asks = tokio::task::JoinSet::new();
    for chunk in requests.chunks(requests.len().div_ceil(24).max(1)) {
        let stores = std::sync::Arc::clone(stores);
        let chunk = chunk.to_vec();
        asks.spawn(async move {
            for one in chunk {
                assert_eq!(stores.access.ask(one.clone()).await, Ok(Asked::Sent(one)));
            }
        });
    }
    while let Some(done) = asks.join_next().await {
        done.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn past_a_thousand_requests_on_one_flare_its_list_and_the_owners_list_hold_the_newest_hundred_from_the_requester_who_sorts_last()
 {
    const COUNT: u64 = 1_200;
    let stores = std::sync::Arc::new(fresh().await);
    created::create(&stores, &[&numbered(0).flare]).await;
    ask_all(&stores, (0..COUNT).map(numbered).collect()).await;
    let now = Timestamp::from_secs(1_000 + COUNT);

    // p1199 sorts last by requester and asked last. Both lists read 101
    // items newest first: the 100 newest and one that says more exist.
    let newest: Vec<String> = (COUNT - 100..COUNT)
        .rev()
        .map(|n| format!("p{n:04}"))
        .collect();
    let owned = stores
        .access
        .of_owner(&numbered(0).owner, now)
        .await
        .unwrap();
    assert_eq!(requesters(&owned), newest);
    assert!(owned.more);
    let on_flare = stores
        .access
        .on_flare(&numbered(0).flare, &numbered(0).owner, now)
        .await
        .unwrap();
    assert_eq!(requesters(&on_flare), newest);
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

#[tokio::test(flavor = "multi_thread")]
async fn a_flares_list_reads_past_more_than_a_thousand_newer_requests_on_the_owners_other_flare() {
    const COUNT: u64 = 1_100;
    let stores = std::sync::Arc::new(fresh().await);
    created::create(&stores, &[&numbered(0).flare, &elsewhere(0).flare]).await;
    let mut requests: Vec<AccessRequest> = (0..150).map(numbered).collect();
    requests.extend((0..COUNT).map(elsewhere));
    ask_all(&stores, requests).await;
    let now = Timestamp::from_secs(100_000 + COUNT);

    // The owner's 1,100 newest requests are on the other flare, so the
    // flare's newest 100 sit past the first 1,000 items that one query
    // reads, and its list follows a second query to find them.
    let on_flare = stores
        .access
        .on_flare(&numbered(0).flare, &numbered(0).owner, now)
        .await
        .unwrap();
    let newest: Vec<String> = (50..150).rev().map(|n| format!("p{n:04}")).collect();
    assert_eq!(requesters(&on_flare), newest);
    assert!(on_flare.more);
    let other = stores
        .access
        .on_flare(&elsewhere(0).flare, &elsewhere(0).owner, now)
        .await
        .unwrap();
    assert_eq!(
        requesters(&other),
        (COUNT - 100..COUNT)
            .rev()
            .map(|n| format!("p{n:04}"))
            .collect::<Vec<_>>()
    );
}
