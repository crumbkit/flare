//! A hosted server's log and `Debug` output: a refused callback logs its
//! refusal, and no state, kept value, session, code, token, form token or
//! client secret reaches the log or a `Debug` output.
//!
//! This test is the only one in its binary, for the reason tests/log.rs
//! gives: a callsite's interest is worked out from the thread that reaches
//! it first, so no other test's thread may reach the request log first.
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

use api::{Api, page_form};
use fake_provider::CLIENT_SECRET;
use harness::{cookie_pair, kinds_held, value};
use hosted::{Hosted, KEPT, SESSION};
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

fn value_of(pair: &str) -> String {
    pair.split_once('=').unwrap().1.to_owned()
}

#[tokio::test(flavor = "current_thread")]
async fn a_refused_hosted_callback_logs_its_refusal_and_no_secret_and_a_good_one_logs_none() {
    let log = Captured::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let hosted = Hosted::start().await;
    let session = hosted.sign_in().await;
    let good = String::from_utf8(flare_core::lock::recovered(&log.0).clone()).unwrap();
    // No message prints the log: a failure is exactly when it can hold a
    // secret, and CI's logs are public.
    assert!(
        good.contains("status=303"),
        "the log of {} lines has no request with status 303",
        good.lines().count()
    );
    assert!(
        !good.contains("sign-in was refused"),
        "a good sign-in logs a refusal"
    );
    hosted.fake.set_email("eve@example.com");
    let (_, location, kept) = hosted.start_sign_in().await;
    let query = hosted.fake.approve(&location);
    let refused = hosted
        .callback(&query)
        .cookie(&format!("{kept}; {session}"))
        .send()
        .await;
    assert_eq!(refused.code().as_deref(), Some("oidc::refused"));
    assert!(cookie_pair(&refused, SESSION).is_none());
    assert_eq!(hosted.read_home(&session).await, 200);
    let text = String::from_utf8(flare_core::lock::recovered(&log.0).clone()).unwrap();
    for part in ["sign-in was refused", "oidc::refused", "NotAllowed"] {
        assert!(
            text.contains(part),
            "the log of {} lines has no {part}",
            text.lines().count()
        );
    }
    let state = location
        .query_pairs()
        .find(|(name, _)| name == "state")
        .map(|(_, state)| state.into_owned())
        .unwrap();
    let code = url::form_urlencoded::parse(query.as_bytes())
        .find(|(name, _)| name == "code")
        .map(|(_, code)| code.into_owned())
        .unwrap();
    let (kept, session) = (value_of(&kept), value_of(&session));
    let held = kinds_held(
        &text,
        &[
            ("the sign-in state", &state),
            ("the provider's code", &code),
            ("the kept state", &kept),
            ("the session", &session),
            ("the client secret", CLIENT_SECRET),
            ("the refused address", "eve@example.com"),
        ],
    );
    assert!(held.is_empty(), "the log holds {held}");
    assert!(!text.contains(KEPT), "the log names the kept-state cookie");

    // The share API's secrets: a CLI token, the confirmation page's form
    // token and a login code that is refused. Neither the log nor the
    // app's Debug output holds one, nor the sign-in's secrets above.
    let api = Api::start().await;
    let alice = api.session("alice").await;
    let page = api.cli_login(Some(&alice)).await;
    assert_eq!(page.status, 200, "{}", page.body);
    let form_token = value(&page_form(&page), "token").to_owned();
    let token = api.token_for("alice").await;
    let (status, _) = api
        .exchange("a-wrong-code-that-is-not-logged", "test")
        .await;
    assert!((400..500).contains(&status), "{status}");
    let text = String::from_utf8(flare_core::lock::recovered(&log.0).clone()).unwrap();
    let alice = value_of(&alice);
    let secrets = [
        ("the sign-in state", state.as_str()),
        ("the provider's code", code.as_str()),
        ("the kept state", kept.as_str()),
        ("the session", session.as_str()),
        ("alice's session", alice.as_str()),
        ("the CLI token", token.as_str()),
        ("the form token", form_token.as_str()),
        ("the wrong login code", "a-wrong-code-that-is-not-logged"),
        ("the client secret", CLIENT_SECRET),
    ];
    for (place, shown) in [
        ("the log", text),
        ("the app's Debug output at start", hosted.debug.clone()),
        (
            "the app's Debug output after the sign-ins",
            hosted.debug_now(),
        ),
        ("the share API app's Debug output", api.hosted.debug_now()),
    ] {
        let held = kinds_held(&shown, &secrets);
        assert!(held.is_empty(), "{place} holds {held}");
    }
}
