//! The usage page on the hosted site: `GET /flare/usage`, off unless the
//! deployment turns it on, and then open to everyone signed in or only to
//! its admins. Each refusal test also shows the admitted case.

use crate::api::Api;
use crate::harness::Reply;
use crate::harness::body::Body;
use flare_contract::UsageReport;
use flare_core::{Budget, Person, Tally, Usage, UsageCounts, UsageError, Weeks};
use flare_server::{Limits, USAGE_RECOUNT, UsagePage, UsageReaders};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;
use tokio::sync::Notify;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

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

/// The reply with the `date` header's value blanked, since two replies a
/// second apart carry different dates; every other byte is compared.
fn undated(reply: Reply) -> (u16, Vec<(String, String)>, Body) {
    let headers = reply
        .headers
        .into_iter()
        .map(|(name, value)| match name.as_str() {
            "date" => (name, String::new()),
            _ => (name, value),
        })
        .collect();
    (reply.status, headers, reply.body)
}

#[tokio::test]
async fn an_off_page_answers_exactly_what_an_unknown_path_answers_for_every_method_accept_and_credential()
 {
    let api = Api::start().await;
    let session = api.session("alice").await;
    let token = api.token_for("alice").await;
    let methods = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];
    let accepts = [
        None,
        Some("text/html"),
        Some("*/*"),
        Some("application/json"),
        Some("application/json; charset=utf-8"),
        Some("application/problem+json"),
        Some("text/html;q=0.5, application/json"),
    ];
    let credentials: [(&str, Option<&str>, Option<String>); 5] = [
        ("none", None, None),
        ("session", Some(session.as_str()), None),
        ("bearer", None, Some(format!("Bearer {token}"))),
        ("malformed bearer", None, Some("Bearer ".to_owned())),
        (
            "session and bearer",
            Some(session.as_str()),
            Some(format!("Bearer {token}")),
        ),
    ];
    for method in methods {
        for same_origin in [false, true] {
            for accept in accepts {
                for (named, cookie, authorization) in &credentials {
                    let ask = |path: &str| {
                        let mut call = api.hosted.request(method, path);
                        if same_origin {
                            call = call.same_origin();
                        }
                        if let Some(accept) = accept {
                            call = call.header("accept", accept);
                        }
                        if let Some(cookie) = cookie {
                            call = call.cookie(cookie);
                        }
                        if let Some(authorization) = authorization {
                            call = call.header("authorization", authorization);
                        }
                        call.send()
                    };
                    let unknown = undated(ask("/flare/nothing-here").await);
                    let off = undated(ask("/flare/usage").await);
                    assert_eq!(
                        off,
                        unknown,
                        "{method} same-origin {same_origin} accept {} credential {named}",
                        accept.unwrap_or("none")
                    );
                }
            }
        }
    }
    let signed_out = api.hosted.get("/flare/usage").send().await;
    assert_eq!(signed_out.status, 404, "{}", signed_out.body);
    assert_eq!(signed_out.code().as_deref(), Some("request::not_found"));
    let on = Api::start_with_usage(UsageReaders::SignedIn).await;
    let alice = on.session("alice").await;
    assert_eq!(usage(&on, &alice).await.status, 200);
    let token = on.token_for("alice").await;
    assert_eq!(usage_with_token(&on, &token, true).await.status, 200);
}

#[tokio::test]
async fn a_browser_with_no_session_is_asked_to_sign_in_and_a_signed_in_one_sees_the_page() {
    let api = Api::start_with_usage(UsageReaders::SignedIn).await;
    let signed_out = api.hosted.get("/flare/usage").send().await;
    assert_eq!(signed_out.status, 401, "{}", signed_out.body);
    assert!(!signed_out.body.contains("<h1>Usage</h1>"));
    let no_token = api
        .hosted
        .get("/flare/usage")
        .header("accept", "application/json")
        .send()
        .await;
    assert_eq!(no_token.status, 401, "{}", no_token.body);
    assert_eq!(no_token.code().as_deref(), Some("auth::sign_in_needed"));
    let bob = api.session("bob").await;
    let page = usage(&api, &bob).await;
    assert_eq!(page.status, 200, "{}", page.body);
    assert!(page.body.contains("<h1>Usage</h1>"));
    // The page loads the header menus' script and no other; a build with
    // no bundle loads none, and the policy allows scripts only with it.
    let menus = page
        .body
        .contains("<script type=\"module\" src=\"/flare/assets/menus-");
    assert_eq!(page.body.matches("<script").count(), usize::from(menus));
    let policy = page.header("content-security-policy").unwrap_or_default();
    assert_eq!(policy.contains("script-src 'self'"), menus, "{policy}");
}

#[tokio::test]
async fn the_page_carries_the_header_in_the_theme_the_appearance_cookie_chooses() {
    let api = Api::start_with_usage(UsageReaders::SignedIn).await;
    let bob = api.session("bob").await;
    let system = usage(&api, &bob).await;
    assert!(
        system.body.contains("<html lang=\"en\">"),
        "{}",
        system.body
    );
    assert!(
        system
            .body
            .contains("<summary class=\"who\" title=\"bob@example.com\">"),
        "{}",
        system.body
    );
    let dark = usage(&api, &format!("{bob}; __Host-flare_appearance=dark")).await;
    assert_eq!(dark.status, 200, "{}", dark.body);
    assert!(
        dark.body.contains("<html lang=\"en\" data-theme=\"dark\">"),
        "{}",
        dark.body
    );
    assert!(
        dark.body
            .contains("<input type=\"hidden\" name=\"back\" value=\"/flare/usage\">"),
        "{}",
        dark.body
    );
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

/// `GET /flare/usage` with the CLI bearer `token`, asking for JSON when
/// `json` is set.
async fn usage_with_token(api: &Api, token: &str, json: bool) -> Reply {
    let call = api.call("GET", "/flare/usage", Some(token));
    let call = if json {
        call.header("accept", "application/json")
    } else {
        call
    };
    call.send().await
}

#[tokio::test]
async fn an_admins_cli_token_reads_the_counts_as_json_with_the_same_numbers_as_the_page() {
    let api = Api::start_with_usage(admins(&["carol"])).await;
    api.own("alice", 3).await;
    let token = api.token_for("carol").await;
    let reply = usage_with_token(&api, &token, true).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert_eq!(reply.header("content-type"), Some("application/json"));
    let report: UsageReport = serde_json::from_str(&reply.body).unwrap();
    assert_eq!(report.documents, 3);
    let carol = api.session("carol").await;
    assert_eq!(report, usage_json(&api, &carol).await);
    let page = usage(&api, &carol).await.body;
    assert!(
        page.contains("<b>3</b><span>Documents</span>"),
        "the usage page does not show 3 documents"
    );
}

#[tokio::test]
async fn a_cli_token_of_someone_who_is_not_an_admin_gets_403_and_starts_no_count() {
    let broken = Broken::new(UsageError::Unavailable);
    let api =
        Api::start_with(|app| app.with_usage(UsagePage::new(broken.clone(), admins(&["carol"]))))
            .await;
    let bob = api.token_for("bob").await;
    let refused = usage_with_token(&api, &bob, true).await;
    assert_eq!(refused.status, 403, "{}", refused.body);
    assert_eq!(refused.code().as_deref(), Some("usage::admins_only"));
    assert_eq!(broken.calls(), 0);
    // The twin: an admin's token starts the count.
    let carol = api.token_for("carol").await;
    let counted = usage_with_token(&api, &carol, true).await;
    assert_eq!(counted.status, 503, "{}", counted.body);
    assert_eq!(counted.code().as_deref(), Some("usage::unavailable"));
    assert_eq!(broken.calls(), 1);
}

#[tokio::test]
async fn a_bad_expired_or_revoked_cli_token_gets_the_401_the_api_routes_give() {
    let api = Api::start_with_usage(UsageReaders::SignedIn).await;
    let issued = api.issued("alice", "studio").await;
    let revoked = issued["token"].as_str().unwrap().to_owned();
    assert_eq!(usage_with_token(&api, &revoked, true).await.status, 200);
    // The last two characters change, so the forged token never equals
    // the real one, whose random part can end in "AA".
    let suffix = if revoked.ends_with("AA") { "BB" } else { "AA" };
    let forged = format!("{}{suffix}", &revoked[..revoked.len() - 2]);
    let id = issued["id"].as_str().unwrap();
    let (status, _) = api
        .read("DELETE", &format!("/api/tokens/{id}"), Some(&revoked))
        .await;
    assert_eq!(status, 204);
    let expiring = api.token_for("bob").await;
    api.hosted.time.advance(91 * DAY);
    for (case, bad) in [
        ("forged", forged.as_str()),
        ("nonsense", "flare_nonsense"),
        ("not a flare token", "something-else"),
        ("revoked", revoked.as_str()),
        ("expired", expiring.as_str()),
    ] {
        let refused = usage_with_token(&api, bad, true).await;
        assert_eq!(refused.status, 401, "the {case} token: {}", refused.body);
        assert_eq!(
            refused.code().as_deref(),
            Some("flare::tokens::sign_in_needed"),
            "the {case} token"
        );
        assert_eq!(
            refused.header("content-type"),
            Some("application/problem+json")
        );
        assert!(
            !refused.body.contains("documents"),
            "the {case} token's answer names documents"
        );
    }
    // The twin: a live token reads the counts.
    let live = api.token_for("carol").await;
    assert_eq!(usage_with_token(&api, &live, true).await.status, 200);
}

#[tokio::test]
async fn a_cli_token_asking_for_the_html_page_gets_the_401_it_got_before() {
    let api = Api::start_with_usage(UsageReaders::SignedIn).await;
    let token = api.token_for("alice").await;
    let page = usage_with_token(&api, &token, false).await;
    assert_eq!(page.status, 401, "{}", page.body);
    assert_eq!(page.code().as_deref(), Some("auth::bad_credential"));
    assert!(!page.body.contains("<h1>Usage</h1>"));
    // The twin: the same token asking for JSON reads the counts.
    assert_eq!(usage_with_token(&api, &token, true).await.status, 200);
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
    assert!(
        page.contains("<b>3</b><span>Documents</span>"),
        "the usage page does not show 3 documents"
    );
    assert!(page.contains("<b>2</b><span>People who have shared a document</span>"));
    assert!(page.contains("<b>1</b><span>Documents shared with everyone signed in</span>"));
    let raw = serde_json::to_string(&report).unwrap();
    for (case, secret) in [
        ("sharer alice", "alice"),
        ("sharer bob", "bob"),
        ("sharer dave", "dave"),
        ("first title", "Quarterly secrets"),
        ("second title", "Hiring plan"),
        ("third title", "Incident notes"),
        ("first flare id", first.as_str()),
        ("third flare id", third.as_str()),
    ] {
        assert!(!page.contains(secret), "the page names the {case}");
        assert!(!raw.contains(secret), "the JSON names the {case}");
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
        assert_eq!(broken.calls(), 1, "the count that failed with: {words}");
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
    // The request that starts the recount gets the earlier result at once,
    // and the recount runs on, still in work when the server stops.
    assert_eq!(usage(&api, &alice).await.status, 200);
    tokio::time::timeout(Duration::from_secs(10), stalls.started.notified())
        .await
        .expect("the recount starts");
    // A request during the recount gets the earlier result at once too.
    assert_eq!(usage(&api, &alice).await.status, 200);
    assert!(!stalls.dropped.load(Ordering::SeqCst));
    api.hosted.stop().await;
    assert!(
        stalls.dropped.load(Ordering::SeqCst),
        "serve returned while the recount still ran"
    );
    assert_eq!(stalls.calls.load(Ordering::SeqCst), 2);
}

/// A counter whose one count waits until the test opens it, and then
/// answers zero of everything. It says when the count has started.
#[derive(Debug, Clone, Default)]
struct Held {
    started: Arc<Notify>,
    open: Arc<Notify>,
}

impl UsageCounts for Held {
    async fn count(&self, weeks: &Weeks, budget: &Budget) -> Result<Usage, UsageError> {
        self.started.notify_one();
        self.open.notified().await;
        Ok(Tally::new(weeks, budget).finish())
    }
}

#[tokio::test]
async fn requests_waiting_for_a_first_count_leave_every_request_slot_free_for_other_pages() {
    let held = Held::default();
    let api =
        Api::start_with(|app| app.with_usage(UsagePage::new(held.clone(), UsageReaders::SignedIn)))
            .await;
    let alice = api.session("alice").await;
    let mut waiting = tokio::task::JoinSet::new();
    waiting.spawn(api.hosted.get("/flare/usage").cookie(&alice).send());
    tokio::time::timeout(Duration::from_secs(10), held.started.notified())
        .await
        .expect("the first count starts");
    // The most readers the server lets wait for the count do so, half of
    // them for the page and half for its JSON. That is every request slot the server
    // has, so a reader that kept its slot would leave none for the inbox.
    let limits = Limits::default();
    assert!(limits.usage_waiters >= limits.in_work);
    for reader in 1..limits.usage_waiters {
        let call = api.hosted.get("/flare/usage").cookie(&alice);
        let call = if reader % 2 == 0 {
            call
        } else {
            call.header("accept", "application/json")
        };
        waiting.spawn(call.send());
    }
    // Each inbox request is a round trip in which the readers reach their
    // wait. A reader that held its slot while it waited would leave the
    // inbox answering 503 `server::busy` within the first few.
    for _ in 0..40 {
        let inbox = api.hosted.get("/inbox").cookie(&alice).send().await;
        assert_eq!(inbox.status, 200, "{}", inbox.body);
    }
    assert!(
        waiting.try_join_next().is_none(),
        "a reader answered before the count finished"
    );
    held.open.notify_one();
    let mut answered = 0;
    while let Some(reader) = tokio::time::timeout(Duration::from_secs(10), waiting.join_next())
        .await
        .expect("every reader gets the counts")
    {
        let reply = reader.unwrap();
        assert_eq!(reply.status, 200, "{}", reply.body);
        if reply.header("content-type") == Some("application/json") {
            let report: UsageReport = serde_json::from_str(&reply.body).unwrap();
            assert_eq!(report.documents, 0);
        } else {
            assert!(reply.body.contains("<h1>Usage</h1>"), "{}", reply.body);
        }
        answered += 1;
    }
    assert_eq!(answered, limits.usage_waiters);
}

#[tokio::test]
async fn more_readers_waiting_for_a_first_count_than_connections_leave_other_pages_answering() {
    let held = Held::default();
    let api =
        Api::start_with(|app| app.with_usage(UsagePage::new(held.clone(), UsageReaders::SignedIn)))
            .await;
    let alice = api.session("alice").await;
    let limits = Limits::default();
    let mut readers = tokio::task::JoinSet::new();
    readers.spawn(api.hosted.get("/flare/usage").cookie(&alice).send());
    tokio::time::timeout(Duration::from_secs(10), held.started.notified())
        .await
        .expect("the first count starts");
    // More readers than the server has connections ask for the counts
    // while the first count is held.
    let total = limits.connections + 8;
    for _ in 1..total {
        readers.spawn(api.hosted.get("/flare/usage").cookie(&alice).send());
    }
    // A reader past the cap answers at once and closes its connection,
    // so another page still finds a connection and answers. Each inbox
    // request is also a round trip in which the readers reach their wait.
    for _ in 0..20 {
        let inbox = tokio::time::timeout(
            Duration::from_secs(5),
            api.hosted.get("/inbox").cookie(&alice).send(),
        )
        .await
        .expect("the inbox answers while readers wait for the count");
        assert_eq!(inbox.status, 200, "{}", inbox.body);
    }
    let mut busy = 0;
    while busy < total - limits.usage_waiters {
        let reader = tokio::time::timeout(Duration::from_secs(5), readers.join_next())
            .await
            .expect("a reader past the cap answers before the count finishes")
            .expect("a reader is left")
            .unwrap();
        assert_eq!(reader.status, 503, "{}", reader.body);
        assert_eq!(reader.code().as_deref(), Some("server::busy"));
        busy += 1;
    }
    held.open.notify_one();
    let mut counted = 0;
    while let Some(reader) = tokio::time::timeout(Duration::from_secs(10), readers.join_next())
        .await
        .expect("every waiting reader gets the counts")
    {
        let reply = reader.unwrap();
        assert_eq!(reply.status, 200, "{}", reply.body);
        assert!(reply.body.contains("<h1>Usage</h1>"), "{}", reply.body);
        counted += 1;
    }
    assert_eq!(counted, limits.usage_waiters);
}

/// The usage journey of `ui/flare/tests/acceptance/usage.spec.ts`, run in
/// Chromium and WebKit against this server and its memory stores, which
/// the browser reaches through a TLS front. carol is the one admin, alice has shared 3 flares, and
/// bob is signed in but no admin; their session cookies stand for their
/// sign-ins in the browser. `FLARE_USAGE_JOURNEY` names the `ui/flare`
/// directory; with it unset the test only checks the two answers.
#[tokio::test(flavor = "multi_thread")]
async fn an_admin_sees_the_usage_page_and_another_person_the_refusal_in_a_browser() {
    let api = Api::start_with_usage_behind_tls(admins(&["carol"])).await;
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
        crate::journey::journey(ui, "usage.spec.ts")
            .env("FLARE_JOURNEY_ORIGIN", &origin)
            .env("FLARE_JOURNEY_COOKIE", &carol)
            .env("FLARE_JOURNEY_OTHER_COOKIE", &bob)
            .status()
    })
    .unwrap();
    assert!(status.success(), "the usage journey failed: {status}");
}
