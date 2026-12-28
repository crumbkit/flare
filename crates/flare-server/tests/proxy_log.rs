//! A hosted server behind a single sign-on proxy logs which check refused a
//! proxy's token, and never the token or the address it names.
//!
//! This test is the only one in its binary, for the reason tests/log.rs
//! gives: a callsite's interest is worked out from the thread that reaches
//! it first, so no other test's thread may reach the log first.
#![cfg(test)]
#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "BASE-5: test code"))]

#[path = "../../flare-auth-oidc/tests/support/fake_proxy.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "the fake proxy issuer is test support: it panics on a broken fixture, and this test uses part of it"
)]
pub mod fake_proxy;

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

#[path = "support/faulty.rs"]
pub mod faulty;

#[path = "support/proxied.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "the proxied harness is test support: it panics on a broken fixture, and this test uses part of it"
)]
pub mod proxied;

use fake_proxy::{EMAIL, Sign};
use harness::kinds_held;
use proxied::Proxied;
use serde_json::json;
use std::io::Write;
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

#[tokio::test(flavor = "current_thread")]
async fn a_refused_proxy_token_logs_its_check_and_no_token_and_a_good_one_logs_none() {
    let log = Captured::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let site = Proxied::start().await;
    let good = site.fake.token(Sign::Rs256);
    let read = site
        .get("/inbox")
        .cookie(&Proxied::cookie(&good))
        .send()
        .await;
    assert_eq!(read.status, 200);
    let before = String::from_utf8(flare_core::lock::recovered(&log.0).clone()).unwrap();
    // No message prints the log: a failure is exactly when it can hold a
    // token, and CI's logs are public.
    assert!(
        !before.contains("refused a credential"),
        "a good token logs a refusal"
    );
    let misdirected = site.fake.token_with(Sign::Rs256, |claims| {
        claims.insert("aud".into(), json!("another-app"));
    });
    let refused = site
        .get("/inbox")
        .cookie(&Proxied::cookie(&misdirected))
        .send()
        .await;
    assert_eq!(refused.code().as_deref(), Some("auth::proxy_refused"));
    let text = String::from_utf8(flare_core::lock::recovered(&log.0).clone()).unwrap();
    assert!(
        text.contains("refused a credential"),
        "the log of {} lines has no refusal",
        text.lines().count()
    );
    assert!(
        text.contains("check=\"audience\"") || text.contains("check=audience"),
        "the log of {} lines names no audience check",
        text.lines().count()
    );
    let held = kinds_held(
        &text,
        &[
            ("the good token", &good),
            ("the misdirected token", &misdirected),
            ("the address", EMAIL),
        ],
    );
    assert!(held.is_empty(), "the log holds {held}");
}
