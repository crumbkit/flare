//! A hosted server's metric lines: with metrics off it writes none and its
//! `served` lines are what they were; with metrics on, a run of sign-ins,
//! a page view, a token exchange, a share, a delete and refusals writes one EMF line
//! for each event, `Totals` counts them as the run made them, and no line
//! holds an address, a token, a code, a session, a share id or a title. A
//! token the usage JSON refuses counts as one the `/api/` routes refuse. A
//! log that refuses every write changes no answer.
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

use api::Api;
use fake_provider::CLIENT_SECRET;
use flare_core::Person;
use flare_server::{Metrics, Totals, UsageReaders};
use serde_json::Value;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A log writer that keeps every byte for the test to read, or refuses
/// every write while `closed` is set, as a closed standard error would.
#[derive(Clone, Default)]
struct Captured {
    bytes: Arc<Mutex<Vec<u8>>>,
    closed: Arc<AtomicBool>,
}

impl Captured {
    /// The text written since byte `from`.
    fn since(&self, from: usize) -> String {
        String::from_utf8(flare_core::lock::recovered(&self.bytes)[from..].to_vec()).unwrap()
    }

    fn len(&self) -> usize {
        flare_core::lock::recovered(&self.bytes).len()
    }
}

impl Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe));
        }
        flare_core::lock::recovered(&self.bytes).extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The JSON of each metric line in `text`.
fn metric_lines(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.split_once("flare::metrics: "))
        .map(|(_, json)| json.to_owned())
        .collect()
}

/// Each `served` line of `text` without its time, request id and
/// milliseconds, which differ between runs.
fn served_shapes(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| line.contains(" served "))
        .map(|line| {
            line[line.find("INFO").unwrap()..]
                .split(' ')
                .filter(|field| !field.starts_with("request=") && !field.starts_with("ms="))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

/// The counts of every metric but `Requests` in the metric lines of
/// `text`.
fn refusals(text: &str) -> Vec<(String, u64)> {
    let mut totals = Totals::default();
    for line in metric_lines(text) {
        totals.add(&line);
    }
    totals
        .by_metric()
        .filter(|(metric, _)| *metric != "Requests")
        .map(|(metric, count)| (metric.to_owned(), count))
        .collect()
}

/// `GET /flare/usage` with the CLI bearer `token`, asking for JSON when
/// `json` is set.
async fn usage_with_token(api: &Api, token: &str, json: bool) -> harness::Reply {
    let call = api.call("GET", "/flare/usage", Some(token));
    let call = if json {
        call.header("accept", "application/json")
    } else {
        call
    };
    call.send().await
}

/// The same requests on either server: alice signs in and reads the page
/// `home`.
async fn sign_in_and_read(api: &Api) -> String {
    let cookie = api.session("alice").await;
    assert_eq!(api.hosted.read_home(&cookie).await, 200);
    cookie
}

/// The exchange counts a refusal from its final answer: a 503 from the
/// token store is not a refused token, and a body the server refuses
/// before the exchange reads it is one.
async fn the_exchange_counts_a_refusal_from_its_final_answer(
    api: &Api,
    log: &Captured,
    token: &str,
) {
    let code = api.code_for("alice").await;
    let from = log.len();
    api.faults.tokens.store(true, Ordering::SeqCst);
    let (status, _) = api.exchange(&code, "test").await;
    assert_eq!(status, 503);
    let (status, _) = api.read("GET", "/api/shares?scope=mine", Some(token)).await;
    assert_eq!(status, 503);
    api.faults.tokens.store(false, Ordering::SeqCst);
    assert_eq!(
        refusals(&log.since(from)),
        [],
        "a 503 from the token store counts no refused token"
    );
    let from = log.len();
    let oversized = api
        .call("POST", "/api/tokens/exchange", None)
        .body("application/json", vec![b' '; 1024 * 1024 + 1])
        .send()
        .await;
    assert_eq!(oversized.status, 413, "{}", oversized.body);
    assert_eq!(
        refusals(&log.since(from)),
        [("TokensRefused".to_owned(), 1)],
        "an oversized exchange body is a refused token"
    );
}

/// A token the usage JSON refuses counts as one the `/api/` routes refuse:
/// a bad, an expired and a revoked token each count one `TokensRefused`.
/// An admin's token, a non-admin's 403 and a token asking for the HTML
/// page count none.
async fn usage_json_counts_a_refused_token_as_the_api_routes_do(log: &Captured) {
    let usage = Api::start_with_usage_and(
        UsageReaders::Admins(vec![Person::try_from("carol@example.com").unwrap()]),
        |app| app.with_metrics(Metrics::new(true)),
    )
    .await;
    let issued = usage.issued("carol", "studio").await;
    let revoked = issued["token"].as_str().unwrap().to_owned();
    let (status, _) = usage
        .read(
            "DELETE",
            &format!("/api/tokens/{}", issued["id"].as_str().unwrap()),
            Some(&revoked),
        )
        .await;
    assert_eq!(status, 204);
    let expiring = usage.token_for("carol").await;
    usage
        .hosted
        .time
        .advance(Duration::from_secs(91 * 24 * 60 * 60));
    let carol = usage.token_for("carol").await;
    let bob = usage.token_for("bob").await;
    // The last two characters change, so the forged token never equals
    // the real one, whose random part can end in "AA".
    let suffix = if carol.ends_with("AA") { "BB" } else { "AA" };
    let forged = format!("{}{suffix}", &carol[..carol.len() - 2]);
    for (bad, kind) in [
        (forged.as_str(), "a bad token"),
        (expiring.as_str(), "an expired token"),
        (revoked.as_str(), "a revoked token"),
    ] {
        let from = log.len();
        let refused = usage_with_token(&usage, bad, true).await;
        assert_eq!(refused.status, 401, "{kind}: {}", refused.body);
        assert_eq!(
            refusals(&log.since(from)),
            [("TokensRefused".to_owned(), 1)],
            "{kind} on the usage JSON counts one refused token"
        );
    }
    for (token, json, status, kind) in [
        (carol.as_str(), true, 200, "an admin's token"),
        (bob.as_str(), true, 403, "a non-admin's token"),
        (
            carol.as_str(),
            false,
            401,
            "a token asking for the HTML page",
        ),
    ] {
        let from = log.len();
        let reply = usage_with_token(&usage, token, json).await;
        assert_eq!(reply.status, status, "{kind}: {}", reply.body);
        assert_eq!(
            refusals(&log.since(from)),
            [],
            "{kind} on the usage page counts no refused token"
        );
    }
}

/// A delete that the server's stop aborts logs one line that names the
/// share's id, so an operator who restores the table can delete it again.
async fn a_delete_that_a_server_stop_cuts_off_logs_the_share_id(log: &Captured) {
    let mut api = Api::start_with_limits(harness::limits(|limits| {
        limits.request_time = Duration::from_secs(3);
    }))
    .await;
    let alice = api.token_for("alice").await;
    let id = api.share(&alice, "Plan", &[], &[]).await;
    api.faults.deletes.store(true, Ordering::SeqCst);
    let from = log.len();
    let (status, answer) = api
        .read("DELETE", &format!("/api/shares/{id}"), Some(&alice))
        .await;
    assert_eq!(status, 202, "{answer}");
    api.hosted.stop().await;
    let text = log.since(from);
    let stopped: Vec<&str> = text
        .lines()
        .filter(|line| line.contains("a delete of a share stopped"))
        .collect();
    assert_eq!(stopped.len(), 1, "{text}");
    assert!(stopped[0].contains(&id), "{}", stopped[0]);
    assert!(!stopped[0].contains("Plan"), "{}", stopped[0]);
}

/// A delete counts one `SharesDeleted` line, which names no share, and
/// writes one log line that names the share's id and neither its title nor
/// its owner's address.
async fn a_delete_counts_one_line_and_logs_the_share_id_alone(log: &Captured) {
    let api = Api::start_with(|app| app.with_metrics(Metrics::new(true))).await;
    let alice = api.token_for("alice").await;
    let title = "Salary bands for the kitchen team";
    let id = api.share(&alice, title, &["bob@example.com"], &[]).await;
    let from = log.len();
    let (status, answer) = api
        .read("DELETE", &format!("/api/shares/{id}"), Some(&alice))
        .await;
    assert_eq!(status, 200, "{answer}");
    let text = log.since(from);
    let deleted: Vec<String> = metric_lines(&text)
        .into_iter()
        .filter(|line| line.contains("SharesDeleted"))
        .collect();
    assert_eq!(deleted.len(), 1, "{text}");
    assert!(!deleted[0].contains(&id), "{}", deleted[0]);
    let logged: Vec<&str> = text
        .lines()
        .filter(|line| line.contains("deleted a share"))
        .collect();
    assert_eq!(logged.len(), 1, "{text}");
    assert!(logged[0].contains(&id), "{}", logged[0]);
    for value in [title, "alice@example.com", "bob@example.com"] {
        assert!(
            !logged[0].contains(value),
            "the log line holds {value}: {}",
            logged[0]
        );
    }
}

/// A reader's 201st comment on one flare and a person's 21st new access
/// request in one day each count one `LimitsReached` line, whose `Reason`
/// names the limit and no person, flare or title.
async fn each_reached_limit_counts_one_line_that_names_only_the_limit(log: &Captured) {
    let api = Api::start_asking_owner_with(|app| app.with_metrics(Metrics::new(true))).await;
    let alice = api.token_for("alice").await;
    let bob = api.token_for("bob").await;
    let mut ids = Vec::new();
    for n in 0..21 {
        ids.push(
            api.share(&alice, &format!("Plan {n}"), &["bob@example.com"], &[])
                .await,
        );
    }
    let carol = api.session("carol").await;
    let from = log.len();
    for n in 0..=200 {
        let body = serde_json::json!({"flare": ids[0], "body": "text", "key": format!("k{n}")});
        let (status, answer) = api.json("POST", "/api/comments", Some(&bob), body).await;
        let expected = if n < 200 { 201 } else { 409 };
        assert_eq!(status, expected, "comment {n}: {answer}");
    }
    for (n, id) in ids.iter().enumerate() {
        let asked = api
            .hosted
            .request("POST", &format!("/s/{id}/access"))
            .cookie(&carol)
            .browser_post_under(None)
            .form(&[])
            .send()
            .await;
        let expected = if n < 20 { 303 } else { 429 };
        assert_eq!(asked.status, expected, "ask {n}: {}", asked.body);
    }
    let text = log.since(from);
    let reasons: Vec<Value> = metric_lines(&text)
        .iter()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|value| value.get("LimitsReached").is_some())
        .map(|value| value["Reason"].clone())
        .collect();
    assert_eq!(reasons, ["comment_limit", "access_limit"], "{text}");
    for line in metric_lines(&text)
        .iter()
        .filter(|line| line.contains("LimitsReached"))
    {
        for value in [
            "bob",
            "carol",
            "alice",
            "example.com",
            ids[0].as_str(),
            "Plan",
        ] {
            assert!(!line.contains(value), "a metric line holds {value}: {line}");
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn metric_lines_count_a_whole_run_hold_no_personal_value_and_never_change_an_answer() {
    let log = Captured::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    // With metrics off, nothing is counted and the served lines stay.
    let off = Api::start().await;
    let from = log.len();
    sign_in_and_read(&off).await;
    let off_text = log.since(from);
    assert!(
        metric_lines(&off_text).is_empty(),
        "metrics off writes no metric line: {off_text}"
    );
    assert!(!off_text.contains("_aws"), "{off_text}");
    let off_served = served_shapes(&off_text);
    assert!(!off_served.is_empty(), "{off_text}");

    // With metrics on, every event writes its line.
    let api = Api::start_with(|app| app.with_metrics(Metrics::new(true))).await;
    let from = log.len();
    let cookie = sign_in_and_read(&api).await;
    let on_served = served_shapes(&log.since(from));
    assert_eq!(
        on_served, off_served,
        "the served lines are the same with metrics on"
    );
    let code = api.code_for("alice").await;
    let (status, issued) = api.exchange(&code, "test").await;
    assert_eq!(status, 201, "the exchange answered {issued}");
    let token = issued["token"].as_str().unwrap().to_owned();
    let token_id = issued["id"].as_str().unwrap().to_owned();
    let title = "Quarterly plan for the kitchen";
    let id = api.share(&token, title, &["bob@example.com"], &[]).await;
    let (status, _) = api.exchange("not-a-login-code", "test").await;
    assert!((400..500).contains(&status), "{status}");
    let (status, _) = api
        .read("GET", "/api/shares?scope=mine", Some("flare_not-a-token"))
        .await;
    assert_eq!(status, 401);
    let refused = api
        .hosted
        .callback("state=abcdefabcdefabcdef&code=a-code-that-is-not-logged")
        .send()
        .await;
    assert_eq!(refused.code().as_deref(), Some("oidc::refused"));

    let text = log.since(from);
    let lines = metric_lines(&text);
    let mut totals = Totals::default();
    for line in &lines {
        totals.add(line);
    }
    assert_eq!(totals.skipped(), 0, "{text}");
    let served = u64::try_from(text.matches(" served ").count()).unwrap();
    let counted: Vec<(&str, u64)> = totals.by_metric().collect();
    assert_eq!(
        counted,
        [
            ("Requests", served),
            ("SharesCreated", 1),
            ("SignIns", 2),
            ("SignInsRefused", 1),
            ("TokensExchanged", 1),
            ("TokensRefused", 2),
        ],
        "{text}"
    );
    let reasons: Vec<Value> = lines
        .iter()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|value| value.get("SignInsRefused").is_some())
        .map(|value| value["Reason"].clone())
        .collect();
    assert_eq!(reasons, ["no_kept_state"]);
    for line in &lines {
        let value: Value = serde_json::from_str(line).unwrap();
        for key in value.as_object().unwrap().keys() {
            assert!(
                [
                    "_aws",
                    "Route",
                    "StatusClass",
                    "Reason",
                    "Requests",
                    "SharesCreated",
                    "SignIns",
                    "SignInsRefused",
                    "TokensExchanged",
                    "TokensRefused",
                ]
                .contains(&key.as_str()),
                "{line}"
            );
        }
        for value in [
            "alice@example.com",
            "bob@example.com",
            "alice",
            "bob",
            token_id.as_str(),
            "example.com",
            token.as_str(),
            code.as_str(),
            cookie.split_once('=').unwrap().1,
            CLIENT_SECRET,
            "a-code-that-is-not-logged",
            "abcdefabcdefabcdef",
            "flare_not-a-token",
            id.as_str(),
            title,
            "127.0.0.1",
            api.hosted.authority.as_str(),
        ] {
            assert!(!line.contains(value), "a metric line holds {value}: {line}");
        }
    }

    the_exchange_counts_a_refusal_from_its_final_answer(&api, &log, &token).await;
    usage_json_counts_a_refused_token_as_the_api_routes_do(&log).await;
    each_reached_limit_counts_one_line_that_names_only_the_limit(&log).await;
    a_delete_counts_one_line_and_logs_the_share_id_alone(&log).await;
    a_delete_that_a_server_stop_cuts_off_logs_the_share_id(&log).await;

    // A log that refuses every write changes no answer.
    log.closed.store(true, Ordering::SeqCst);
    let reply = api.hosted.read_home_reply(&cookie).await;
    log.closed.store(false, Ordering::SeqCst);
    assert_eq!(reply.status, 200, "{}", reply.body);
}
