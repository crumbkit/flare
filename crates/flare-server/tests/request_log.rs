//! The request log: every warning that a request's work logs, on its own
//! task or another, names the request's id, and a comment post logs its
//! idempotency key in one field (SVC-9, SVC-10).
//!
//! This test is the only one in its binary, for the reason
//! tests/hosted_log.rs gives: a callsite's interest is worked out from the
//! thread that reaches it first, so no other test's thread may reach the
//! log first.
#![cfg(test)]
#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "BASE-5: test code"))]

#[path = "../../flare-auth-oidc/tests/support/fake_provider.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::missing_errors_doc,
    clippy::must_use_candidate,
    reason = "the fake provider is test support: it panics on a broken fixture, and each test reads what it returns"
)]
pub mod fake_provider;

#[path = "support/scratch.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::new_without_default,
    reason = "the scratch directory is shared test support, which panics on a broken fixture"
)]
pub mod scratch;

#[path = "support/harness.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "the harness is test support: it panics on a broken fixture, and each test reads what it returns"
)]
pub mod harness;

#[path = "support/tls_front.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "the TLS front is test support: it panics on a broken fixture"
)]
pub mod tls_front;

#[path = "support/hosted.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "the hosted harness is test support: it panics on a broken fixture, and each test reads what it returns"
)]
pub mod hosted;

#[path = "support/faulty.rs"]
pub mod faulty;

#[path = "support/api.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "the API harness is test support: it panics on a broken fixture, and each test reads what it returns"
)]
pub mod api;

use api::Api;
use flare_core::{Budget, Usage, UsageCounts, UsageError, Weeks};
use flare_server::{UsagePage, UsageReaders};
use serde_json::json;
use std::io::Write;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

/// A log writer that keeps every byte for the test to read.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        flare_core::lock::recovered(&self.0).extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Captured {
    fn text(&self) -> String {
        String::from_utf8(flare_core::lock::recovered(&self.0).clone()).unwrap()
    }
}

/// A counter whose every count fails as a store that does not answer.
#[derive(Debug, Clone, Copy)]
struct Broken;

impl UsageCounts for Broken {
    async fn count(&self, _weeks: &Weeks, _budget: &Budget) -> Result<Usage, UsageError> {
        Err(UsageError::Unavailable)
    }
}

/// The one line of `text` that holds `words`.
fn line_with<'a>(text: &'a str, words: &str) -> &'a str {
    let lines: Vec<&str> = text.lines().filter(|line| line.contains(words)).collect();
    assert_eq!(lines.len(), 1, "{} lines hold {words}", lines.len());
    lines[0]
}

/// The request id that `line` names in its span.
fn request_id(line: &str) -> String {
    let (_, after) = line
        .split_once("request{request_id=")
        .unwrap_or_else(|| panic!("no request id in a line of {} bytes", line.len()));
    after.split('}').next().unwrap().to_owned()
}

#[tokio::test(flavor = "current_thread")]
async fn a_store_warning_carries_the_request_id_and_a_comment_post_logs_its_idempotency_key() {
    let log = Captured::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let api =
        Api::start_with(|app| app.with_usage(UsagePage::new(Broken, UsageReaders::SignedIn))).await;
    let alice = api.token_for("alice").await;
    // A warning on the request's own task.
    api.faults.past_recipients.store(true, Ordering::SeqCst);
    let flare = api.share(&alice, "Notes", &["bob@example.com"], &[]).await;
    api.faults.past_recipients.store(false, Ordering::SeqCst);
    // A warning from the usage count, which runs on a task of its own.
    let session = api.session("alice").await;
    let counted = api.hosted.get("/flare/usage").cookie(&session).send().await;
    assert_eq!(counted.status, 503, "{}", counted.body);
    let text = log.text();
    let shared = request_id(line_with(&text, "past recipients was not written"));
    let counting = request_id(line_with(&text, "a usage count failed"));
    assert_ne!(shared, counting);
    // The twin: a request that warns of nothing writes no warning, and its
    // served line still names its id.
    let before = log.text().len();
    let (status, _) = api.read("GET", "/api/teams", Some(&alice)).await;
    assert_eq!(status, 200);
    let after = log.text();
    assert!(!after[before..].contains("WARN"));
    assert!(after[before..].contains("served"));

    // The comment's key: the same in every line of one post and its
    // replay, and a different post's key differs.
    let body = |key: &str| json!({"flare": flare, "body": "text", "key": key});
    let (status, _) = api
        .json("POST", "/api/comments", Some(&alice), body("k-first-1"))
        .await;
    assert_eq!(status, 201);
    let (status, _) = api
        .json("POST", "/api/comments", Some(&alice), body("k-first-1"))
        .await;
    assert_eq!(status, 200);
    let (status, _) = api
        .json("POST", "/api/comments", Some(&alice), body("k-second-2"))
        .await;
    assert_eq!(status, 201);
    let text = log.text();
    let keyed = |key: &str| {
        text.lines()
            .filter(|line| line.contains(&format!("flare.idempotency.key={key}")))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let first = keyed("k-first-1");
    assert_eq!(first.len(), 4, "{first:?}");
    assert!(first[1].contains("outcome=\"created\"") || first[1].contains("outcome=created"));
    assert!(first[3].contains("outcome=\"replayed\"") || first[3].contains("outcome=replayed"));
    assert_eq!(keyed("k-second-2").len(), 2);
    // A key that fails its check is refused and never logged.
    let (status, _) = api
        .json("POST", "/api/comments", Some(&alice), body("bad key!"))
        .await;
    assert_eq!(status, 400);
    assert!(!log.text().contains("bad key!"));
}
