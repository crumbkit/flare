//! Plan test 14: shutdown, `/up` and a panicking handler.

use crate::fake_provider::TokenReply;
use crate::harness::{exchange, limits};
use crate::hosted::{Admits, Hosted};
use flare_server::Stopped;
use std::time::Duration;

/// Starts a sign-in callback on `hosted` whose token request the fake
/// provider holds, and returns its task once the provider has the request.
async fn held_callback(hosted: &Hosted) -> tokio::task::JoinHandle<crate::harness::Reply> {
    let (_, location, kept) = hosted.start_sign_in().await;
    let query = hosted.fake.approve(&location);
    hosted.fake.token_reply(TokenReply::Hold);
    let before = hosted.fake.token_requests();
    let raw = hosted.callback(&query).cookie(&kept).bytes();
    let port = hosted.port;
    #[expect(
        clippy::disallowed_methods,
        reason = "the test awaits the request's task"
    )]
    let request = tokio::spawn(async move { exchange(port, &raw).await });
    let started = flare_core::clock::instant();
    while hosted.fake.token_requests() == before {
        assert!(
            flare_core::clock::elapsed(started) < Duration::from_secs(10),
            "the provider never got the token request"
        );
        tokio::task::yield_now().await;
    }
    request
}

#[tokio::test]
async fn shutdown_lets_a_slow_hosted_request_finish_and_closes_the_listener() {
    let mut hosted = Hosted::start().await;
    let port = hosted.port;
    let request = held_callback(&hosted).await;
    let fake = hosted.fake.clone();
    let release = async move {
        #[expect(
            clippy::disallowed_methods,
            reason = "the provider answers once shutdown has begun"
        )]
        tokio::time::sleep(Duration::from_millis(200)).await;
        fake.token_reply(TokenReply::Normal);
    };
    let (stopped, ()) = tokio::join!(hosted.stop(), release);
    assert_eq!(stopped, Stopped::Shutdown);
    assert_eq!(request.await.unwrap().status, 303);
    assert!(
        tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_drain_past_its_limit_stops_a_hosted_request_in_work_before_serve_returns() {
    let mut hosted = Hosted::start_with(
        Admits::AllowList,
        Some(limits(|limits| limits.drain = Duration::from_millis(200))),
    )
    .await;
    let request = held_callback(&hosted).await;
    assert_eq!(hosted.stop().await, Stopped::Shutdown);
    hosted.fake.token_reply(TokenReply::Normal);
    assert!(
        request.await.is_err(),
        "the connection closes with no reply"
    );
}
