//! The scan for team grants under its own deadline, against a stand-in
//! that answers each page of a scan after a delay.

use super::settle;
use crate::dynamodb::Table;
use crate::dynamodb::retry::Policy;
use crate::dynamodb::teams_kind::{TeamsKind, TeamsKindError};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

/// How the stand-in answers a scan: each page after `delay`, and the last
/// page after `pages` pages, or never.
#[derive(Clone, Copy)]
struct Scans {
    delay: Duration,
    pages: Option<usize>,
}

/// The target and body length of one request, or `None` at the end of the
/// connection.
fn request(reader: &mut BufReader<TcpStream>) -> Option<String> {
    let mut target = String::new();
    let mut length = 0;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        let (name, value) = line.split_once(':').unwrap_or((line, ""));
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.trim().parse().unwrap(),
            "x-amz-target" => value.trim().clone_into(&mut target),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    Some(target)
}

/// Answers the requests of one connection: no marker, the scan as `scans`
/// says, and every transaction applied.
fn serve(stream: TcpStream, scans: Scans) {
    let mut writer = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);
    let mut pages = 0;
    while let Some(target) = request(&mut reader) {
        let body = if target.ends_with(".Scan") {
            #[expect(
                clippy::disallowed_methods,
                reason = "the stand-in delays each page of a scan, as a large table does"
            )]
            std::thread::sleep(scans.delay);
            pages += 1;
            if scans.pages.is_some_and(|last| pages >= last) {
                r#"{"Count":0,"ScannedCount":1,"Items":[]}"#
            } else {
                r#"{"Count":0,"ScannedCount":1,"Items":[],"LastEvaluatedKey":{"pk":{"S":"P"},"sk":{"S":"S"}}}"#
            }
        } else {
            "{}"
        };
        let answer = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/x-amz-json-1.0\r\ncontent-length: {}\r\n\r\n{body}",
            body.len()
        );
        if writer.write_all(answer.as_bytes()).is_err() {
            return;
        }
    }
}

/// A table on a stand-in that answers scans as `scans` says, under a call
/// deadline of `deadline`.
fn table(scans: Scans, deadline: Duration) -> Table {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    #[expect(
        clippy::disallowed_methods,
        reason = "the stand-in answers on its own threads, which end with the test process"
    )]
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            #[expect(
                clippy::disallowed_methods,
                reason = "the stand-in answers each connection on its own thread"
            )]
            std::thread::spawn(move || serve(stream, scans));
        }
    });
    Table::at(
        &endpoint,
        Policy {
            deadline,
            ..Policy::STORE
        },
    )
}

#[tokio::test]
async fn a_teams_scan_past_its_deadline_names_the_scan_and_its_limit() {
    let scans = Scans {
        delay: Duration::from_millis(200),
        pages: None,
    };
    let limit = Duration::from_secs(1);
    let settled = settle(
        &table(scans, Duration::from_secs(20)),
        TeamsKind::Directory,
        limit,
    )
    .await;
    assert_eq!(settled, Err(TeamsKindError::ScanTooSlow { limit }));
    let message = settled.unwrap_err().to_string();
    assert_eq!(
        message,
        "the scan of the table for team grants stopped after its limit of 1 second, so nothing was written"
    );
}

#[test]
fn a_teams_scan_limit_in_whole_minutes_is_stated_in_minutes() {
    let limit = Duration::from_secs(5 * 60);
    assert_eq!(
        TeamsKindError::ScanTooSlow { limit }.to_string(),
        "the scan of the table for team grants stopped after its limit of 5 minutes, so nothing was written"
    );
    let limit = Duration::from_millis(1_500);
    assert!(
        TeamsKindError::ScanTooSlow { limit }
            .to_string()
            .contains("its limit of 1.5 seconds,")
    );
}

#[tokio::test]
async fn a_teams_scan_within_its_deadline_finishes_though_it_outlasts_a_store_call() {
    let scans = Scans {
        delay: Duration::from_millis(100),
        pages: Some(4),
    };
    // The four pages take 400 milliseconds, past the 200 of one store call.
    let table = table(scans, Duration::from_millis(200));
    let settled = settle(&table, TeamsKind::Directory, Duration::from_secs(5)).await;
    assert_eq!(settled, Ok(()));
}
