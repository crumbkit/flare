//! Runs the access request suite against the in-memory store, so the suite
//! is known to pass on a correct implementation.
#![cfg(test)]

use flare_core::contract::access_requests::{self, AccessFixture};
use flare_core::contract::{Threads, block_on};
use flare_core::memory::MemoryAccessRequests;

macro_rules! suite {
    ($($name:ident),* $(,)?) => {$(
        #[test]
        fn $name() {
            let fixture = AccessFixture::standard().unwrap();
            block_on(access_requests::$name(&MemoryAccessRequests::new(), &fixture)).unwrap();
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

#[test]
fn concurrent_asks_store_one_request() {
    let fixture = AccessFixture::standard().unwrap();
    let store = MemoryAccessRequests::new();
    block_on(access_requests::concurrent_asks_store_one_request(
        &store, &fixture, &Threads,
    ))
    .unwrap();
}

#[test]
fn the_daily_limit_holds() {
    let fixture = AccessFixture::standard().unwrap();
    let store = MemoryAccessRequests::new().with_day_limit(3);
    block_on(access_requests::the_daily_limit_holds(
        &store, &fixture, 3, &Threads,
    ))
    .unwrap();
}
