//! The usage page on the hosted site: `GET /flare/usage`, off unless the
//! deployment turns it on, and then open to everyone signed in or only to
//! its admins. Each refusal test also shows the admitted case.

use crate::api::Api;
use crate::harness::Reply;
use flare_contract::UsageReport;
use flare_core::{Budget, Person, Tally, Usage, UsageCounts, UsageError, Weeks};
use flare_server::{USAGE_RECOUNT, UsagePage, UsageReaders};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::sync::Notify;

async fn usage(api: &Api, cookie: &str) -> Reply {
    api.hosted.get("/flare/usage").cookie(cookie).send().await
}

async fn usage_json(api: &Api, cookie: &str) -> UsageReport {
    let reply = api
        .hosted
        .get("/flare/usage")
        .cookie(cookie)
        .header("accept", "application/json")
        .send()
        .await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert_eq!(reply.header("content-type"), Some("application/json"));
    serde_json::from_str(&reply.body).unwrap()
}

fn admins(names: &[&str]) -> UsageReaders {
    UsageReaders::Admins(
        names
            .iter()
            .map(|name| Person::try_from(format!("{name}@example.com").as_str()).unwrap())
            .collect(),
    )
}

#[tokio::test]
async fn an_off_page_answers_the_unknown_path_page_signed_in_or_not() {
    let api = Api::start().await;
    let unknown = api.hosted.get("/flare/nothing-here").send().await;
    let signed_out = api.hosted.get("/flare/usage").send().await;
    assert_eq!(signed_out.status, 404, "{}", signed_out.body);
    assert!(signed_out.body.contains("request::not_found"));
    assert_eq!(signed_out.body, unknown.body);
    let alice = api.session("alice").await;
    let signed_in = usage(&api, &alice).await;
    assert_eq!(signed_in.status, 404, "{}", signed_in.body);
    assert!(signed_in.body.contains("request::not_found"));
    let on = Api::start_with_usage(UsageReaders::SignedIn).await;
    let alice = on.session("alice").await;
    assert_eq!(usage(&on, &alice).await.status, 200);
}

#[tokio::test]
async fn a_browser_with_no_session_is_asked_to_sign_in_and_a_signed_in_one_sees_the_page() {
    let api = Api::start_with_usage(UsageReaders::SignedIn).await;
    let signed_out = api.hosted.get("/flare/usage").send().await;
    assert_eq!(signed_out.status, 401, "{}", signed_out.body);
    assert!(!signed_out.body.contains("<h1>Usage</h1>"));
    let bob = api.session("bob").await;
    let page = usage(&api, &bob).await;
    assert_eq!(page.status, 200, "{}", page.body);
    assert!(page.body.contains("<h1>Usage</h1>"));
    assert!(!page.body.contains("<script"));
}

#[tokio::test]
async fn under_admins_a_signed_in_person_who_is_not_an_admin_gets_403_and_an_admin_sees_the_page() {
    let api = Api::start_with_usage(admins(&["carol"])).await;
    let bob = api.session("bob").await;
    let refused = usage(&api, &bob).await;
    assert_eq!(refused.status, 403, "{}", refused.body);
    assert!(refused.body.contains("usage::admins_only"));
    assert!(
        refused
            .body
            .contains("Only this site&#39;s admins can see the usage page.")
            || refused
                .body
                .contains("Only this site's admins can see the usage page.")
    );
    assert!(!refused.body.contains("<h1>Usage</h1>"));
    let as_json = api
        .hosted
        .get("/flare/usage")
        .cookie(&bob)
        .header("accept", "application/json")
        .send()
        .await;
    assert_eq!(as_json.status, 403);
    assert!(as_json.body.contains("usage::admins_only"));
    let carol = api.session("carol").await;
    assert_eq!(usage(&api, &carol).await.status, 200);
}

#[tokio::test]
async fn the_page_and_its_json_carry_the_same_numbers_and_name_no_one() {
    let api = Api::start_with_usage(UsageReaders::SignedIn).await;
    let alice = api.token_for("alice").await;
    let bob = api.token_for("bob").await;
    let first = api
        .share_markdown(
            &alice,
            "Quarterly secrets",
            "# One\n",
            &["dave@example.com"],
        )
        .await;
    api.share_markdown(&alice, "Hiring plan", "# Two\n", &["everyone"])
        .await;
    let third = api
        .share_markdown(&bob, "Incident notes", "# Three\n", &[])
        .await;
    let carol = api.session("carol").await;
    let report = usage_json(&api, &carol).await;
    assert_eq!(
        (
            report.documents,
            report.versions_published,
            report.people_who_shared
        ),
        (3, 3, 2)
    );
    assert_eq!(report.shared_with_everyone, 1);
    assert_eq!(report.weeks.len(), 12);
    let page = usage(&api, &carol).await.body;
    assert!(page.contains("<b>3</b><span>Documents</span>"), "{page}");
    assert!(page.contains("<b>2</b><span>People who have shared a document</span>"));
    assert!(page.contains("<b>1</b><span>Documents shared with everyone signed in</span>"));
    let raw = serde_json::to_string(&report).unwrap();
    for secret in [
        "alice",
        "bob",
        "dave",
        "Quarterly secrets",
        "Hiring plan",
        "Incident notes",
        first.as_str(),
        third.as_str(),
    ] {
        assert!(!page.contains(secret), "the page names {secret}");
        assert!(!raw.contains(secret), "the JSON names {secret}");
    }
}

#[tokio::test]
async fn a_count_within_the_recount_window_shows_the_kept_result() {
    let api = Api::start_with_usage(UsageReaders::SignedIn).await;
    let carol = api.session("carol").await;
    assert_eq!(usage_json(&api, &carol).await.documents, 0);
    api.own("alice", 2).await;
    assert_eq!(usage_json(&api, &carol).await.documents, 0);
}

/// A counter whose every count fails with its error, and which counts how
/// often it was asked.
#[derive(Debug, Clone)]
struct Broken(UsageError, Arc<AtomicU32>);

impl Broken {
    fn new(error: UsageError) -> Self {
        Self(error, Arc::default())
    }

    fn calls(&self) -> u32 {
        self.1.load(Ordering::SeqCst)
    }
}

impl UsageCounts for Broken {
    async fn count(&self, _weeks: &Weeks, _budget: &Budget) -> Result<Usage, UsageError> {
        self.1.fetch_add(1, Ordering::SeqCst);
        Err(self.0)
    }
}

/// The words the failure page gives for each limit a count can hit.
const FAILURES: [(UsageError, &str); 3] = [
    (
        UsageError::Unavailable,
        "The usage counts could not be read, because a store did not answer. Try again later.",
    ),
    (
        UsageError::Deadline,
        "The usage counts could not be read, because counting took longer than 20 seconds. Try again later.",
    ),
    (
        UsageError::TooManyItems,
        "The usage counts could not be read, because the stores hold more than 500,000 items, the most one count reads. Try again later.",
    ),
];

#[tokio::test]
async fn a_failed_count_with_no_earlier_result_answers_503_naming_the_limit_it_hit() {
    for (error, words) in FAILURES {
        let broken = Broken::new(error);
        let api = Api::start_with(|app| {
            app.with_usage(UsagePage::new(broken.clone(), UsageReaders::SignedIn))
        })
        .await;
        let alice = api.session("alice").await;
        let failed = usage(&api, &alice).await;
        assert_eq!(failed.status, 503, "{}", failed.body);
        assert!(failed.body.contains("usage::unavailable"));
        assert!(
            failed.body.contains(&format!("<b>{words}</b>")),
            "{}",
            failed.body
        );
        assert!(failed.body.contains("href=\"/flare/usage\""));
        let as_json = api
            .hosted
            .get("/flare/usage")
            .cookie(&alice)
            .header("accept", "application/json")
            .send()
            .await;
        assert_eq!(as_json.status, 503, "{}", as_json.body);
        let problem: serde_json::Value = serde_json::from_str(&as_json.body).unwrap();
        assert_eq!(problem["code"], "usage::unavailable");
        assert_eq!(problem["title"], words);
        // The page and the JSON answered from one count.
        assert_eq!(broken.calls(), 1, "{error:?}");
    }
}

#[tokio::test]
async fn views_and_retries_of_a_failed_count_within_the_recount_window_read_the_store_once() {
    let broken = Broken::new(UsageError::TooManyItems);
    let api = Api::start_with(|app| {
        app.with_usage(UsagePage::new(broken.clone(), UsageReaders::SignedIn))
    })
    .await;
    let alice = api.session("alice").await;
    for _ in 0..6 {
        assert_eq!(usage(&api, &alice).await.status, 503);
    }
    assert_eq!(broken.calls(), 1);
    // The twin: a page that counts well answers 200 from its one count.
    let api = Api::start_with_usage(UsageReaders::SignedIn).await;
    let alice = api.session("alice").await;
    for _ in 0..6 {
        assert_eq!(usage(&api, &alice).await.status, 200);
    }
}

/// A counter whose first count answers at once and whose later counts never
/// end. It says when a later count has started, and whether that count's
/// future has been dropped.
#[derive(Debug, Clone, Default)]
struct Stalls {
    calls: Arc<AtomicU32>,
    started: Arc<Notify>,
    dropped: Arc<AtomicBool>,
}

/// Marks its count as dropped when the count's future is dropped.
struct DropMark(Arc<AtomicBool>);

impl Drop for DropMark {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

impl UsageCounts for Stalls {
    async fn count(&self, weeks: &Weeks, budget: &Budget) -> Result<Usage, UsageError> {
        if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
            return Ok(Tally::new(weeks, budget).finish());
        }
        let _mark = DropMark(self.dropped.clone());
        self.started.notify_one();
        std::future::pending().await
    }
}

#[tokio::test]
async fn stopping_the_server_during_a_count_ends_the_count_before_serve_returns() {
    let stalls = Stalls::default();
    let mut api = Api::start_with(|app| {
        app.with_usage(UsagePage::new(stalls.clone(), UsageReaders::SignedIn))
    })
    .await;
    let alice = api.session("alice").await;
    assert_eq!(usage(&api, &alice).await.status, 200);
    api.hosted.time.advance(USAGE_RECOUNT);
    // The request that starts the recount waits for it, on a connection the
    // test holds open; it is still in work when the server stops.
    let mut waiting = TcpStream::connect(("127.0.0.1", api.hosted.port))
        .await
        .unwrap();
    let request = format!(
        "GET /flare/usage HTTP/1.1\r\nHost: {}\r\nCookie: {alice}\r\n\r\n",
        api.hosted.authority
    );
    waiting.write_all(request.as_bytes()).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), stalls.started.notified())
        .await
        .expect("the recount starts");
    // A request during the recount gets the earlier result at once.
    assert_eq!(usage(&api, &alice).await.status, 200);
    assert!(!stalls.dropped.load(Ordering::SeqCst));
    api.hosted.stop().await;
    assert!(
        stalls.dropped.load(Ordering::SeqCst),
        "serve returned while the recount still ran"
    );
    assert_eq!(stalls.calls.load(Ordering::SeqCst), 2);
    drop(waiting);
}

/// The usage journey of `ui/flare/tests/acceptance/usage.spec.ts`, run
/// against this server and its memory stores in the journeys' Chromium and
/// WebKit projects. carol is the one admin, alice has shared 3 flares, and
/// bob is signed in but no admin; their session cookies stand for their
/// sign-ins in the browser. `FLARE_USAGE_JOURNEY` names the `ui/flare`
/// directory; with it unset the test only checks the two answers.
#[tokio::test(flavor = "multi_thread")]
async fn an_admin_sees_the_usage_page_and_another_person_the_refusal_in_a_browser() {
    let api = Api::start_with_usage(admins(&["carol"])).await;
    api.own("alice", 3).await;
    let carol = api.session("carol").await;
    let bob = api.session("bob").await;
    assert_eq!(usage(&api, &carol).await.status, 200);
    assert_eq!(usage(&api, &bob).await.status, 403);
    #[expect(
        clippy::disallowed_methods,
        reason = "CI names the ui/flare directory for the journey this test starts"
    )]
    let Some(ui) = std::env::var_os("FLARE_USAGE_JOURNEY") else {
        return;
    };
    let origin = api.hosted.origin.clone();
    let status = tokio::task::block_in_place(|| {
        #[expect(
            clippy::disallowed_methods,
            reason = "the test runs Playwright, which drives a browser against this server, and waits for it to exit"
        )]
        std::process::Command::new("pnpm")
            .args(["exec", "playwright", "test", "tests/acceptance/usage.spec.ts"])
            .current_dir(ui)
            .env("FLARE_JOURNEY_ORIGIN", &origin)
            .env("FLARE_JOURNEY_COOKIE", &carol)
            .env("FLARE_JOURNEY_OTHER_COOKIE", &bob)
            .status()
    })
    .unwrap();
    assert!(status.success(), "the usage journey failed: {status}");
}
