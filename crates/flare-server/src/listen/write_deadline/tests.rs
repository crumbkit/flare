use super::WriteDeadline;
use std::io;
use std::time::Duration;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

#[tokio::test]
async fn a_write_that_the_other_end_never_reads_fails_once_the_write_time_passes() {
    let (near, _far) = tokio::io::duplex(64);
    let mut near = WriteDeadline::new(near, Duration::from_millis(50));
    let written = tokio::time::timeout(Duration::from_secs(10), near.write_all(&[0; 1024]))
        .await
        .expect("the write fails within the write time");
    assert_eq!(written.unwrap_err().kind(), io::ErrorKind::TimedOut);
}

#[tokio::test]
async fn writes_that_go_on_more_slowly_than_the_write_time_in_all_are_never_cut_off() {
    let (near, mut far) = tokio::io::duplex(64);
    let mut near = WriteDeadline::new(near, Duration::from_millis(200));
    let reader = async move {
        let mut got = Vec::new();
        let mut chunk = [0; 64];
        while got.len() < 1024 {
            #[expect(
                clippy::disallowed_methods,
                reason = "the reader is slow on purpose, so each write waits on it"
            )]
            tokio::time::sleep(Duration::from_millis(20)).await;
            let read = far.read(&mut chunk).await.unwrap();
            got.extend_from_slice(&chunk[..read]);
        }
        got.len()
    };
    let (written, read) = tokio::join!(near.write_all(&[1; 1024]), reader);
    written.unwrap();
    assert_eq!(read, 1024);
}
