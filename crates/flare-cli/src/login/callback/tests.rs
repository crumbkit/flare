use super::Callback;
use std::time::Duration;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;
use tokio::time::Instant;

const STATE: &str = "0123456789abcdef0123456789abcdef";
const CODE: &str = "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFG";

#[tokio::test]
async fn an_idle_connection_does_not_hold_the_callback_behind_it() {
    let callback = Callback::bind().await.unwrap();
    let port = callback.port();
    let started = Instant::now();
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
    let waited = callback.code_reading(
        "https://flare.example.org",
        STATE,
        Duration::from_secs(30),
        Duration::from_millis(300),
    );
    let (code, answer) = tokio::join!(waited, browser);
    assert!(code.is_ok(), "{:?}", code.err());
    assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "the callback waited {:?}",
        started.elapsed()
    );
}
