use super::Callback;
use std::time::Duration;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

const STATE: &str = "0123456789abcdef0123456789abcdef";
const CODE: &str = "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFG";

#[tokio::test]
async fn an_idle_connection_does_not_hold_the_callback_behind_it() {
    let callback = Callback::bind().await.unwrap();
    let port = callback.port();
    let browser = async move {
        // A connection that opens first and never sends a byte.
        let idle = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let request = format!("GET /callback?code={CODE}&state={STATE} HTTP/1.1\r\n\r\n");
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.unwrap();
        drop(idle);
        answer
    };
    // The callback waits up to an hour, so one held behind the idle
    // connection would run until the test runner stops the test.
    let waited = callback.code_reading(
        "https://flare.example.org",
        STATE,
        Duration::from_secs(60 * 60),
        Duration::from_millis(300),
    );
    let (code, answer) = tokio::join!(waited, browser);
    assert!(code.is_ok(), "{:?}", code.err());
    assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");
}

#[test]
fn a_wait_is_named_in_minutes_when_it_is_whole_minutes() {
    assert_eq!(super::waited(Duration::from_secs(300)), "5 minutes");
    assert_eq!(super::waited(Duration::from_secs(60)), "1 minute");
    assert_eq!(super::waited(Duration::from_secs(90)), "90 seconds");
    assert_eq!(super::waited(Duration::from_secs(1)), "1 second");
}

#[tokio::test]
async fn a_wait_that_ends_says_no_response_came_back_from_the_browser() {
    let callback = Callback::bind().await.unwrap();
    let failed = callback
        .code(
            "https://flare.example.org",
            STATE,
            Duration::from_millis(100),
        )
        .await
        .expect_err("the wait ends in a failure");
    let text = failed.to_string();
    assert!(
        text.contains(
            "the browser sign-in did not finish: no response came back from the browser within"
        ),
        "{text}"
    );
}
