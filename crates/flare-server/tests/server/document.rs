//! `GET /api/shares/{id}/document`: who may read it, what it holds beside
//! the reading page of the same version, and each refusal. Each refusal
//! test also shows the admitted case.

use crate::api::{Api, parse};
use crate::harness::Reply;
use serde_json::{Value, json};
use std::sync::atomic::Ordering;
use std::time::Duration;

/// The documents that the browser tests read, and the answers for them.
const EXAMPLES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../ui/flare/tests/fixtures/document"
);

/// The id of a share that does not exist.
const MISSING: &str = "00000000000000000000000000000000";

/// The reply of each way to read version `version` of share `id`, for the
/// person of `cookie` and `token`: the reading page, the document with the
/// cookie and with the token, and the share with the token.
async fn reads(api: &Api, cookie: &str, token: &str, id: &str, version: &str) -> [Reply; 4] {
    let page = format!("/s/{id}?version={version}");
    let document = format!("/api/shares/{id}/document?version={version}");
    let share = format!("/api/shares/{id}?version={version}");
    [
        api.hosted.get(&page).cookie(cookie).send().await,
        api.browser("GET", &document, cookie).send().await,
        api.call("GET", &document, Some(token)).send().await,
        api.call("GET", &share, Some(token)).send().await,
    ]
}

/// Alice's two shares of two versions each, on a site that admits
/// example.com: one granted to bob, frank and the team design, whose member
/// is tess, with frank's grant revoked again, and one granted to everyone.
async fn granted(api: &Api) -> (String, String) {
    let alice = api.token_for("alice").await;
    for (path, body) in [
        ("/api/teams", json!({"name": "design"})),
        (
            "/api/teams/design/members",
            json!({"with": ["tess@example.com"]}),
        ),
    ] {
        let (status, answer) = api.json("POST", path, Some(&alice), body).await;
        assert!(status < 300, "{path}: {answer}");
    }
    let with = ["bob@example.com", "frank@example.com", "team:design"];
    let some = api
        .share_markdown(&alice, "Sailings", "One sails.\n", &with)
        .await;
    api.publish("alice", &some, "Two sail.\n").await;
    let (status, revoked) = api
        .json(
            "DELETE",
            &format!("/api/grants/{some}"),
            Some(&alice),
            json!({"with": ["frank@example.com"]}),
        )
        .await;
    assert_eq!(status, 200, "{revoked}");
    let all = api
        .share_markdown(&alice, "Sailings", "One sails.\n", &["everyone"])
        .await;
    api.publish("alice", &all, "Two sail.\n").await;
    (some, all)
}

#[tokio::test]
async fn page_and_document_admit_the_same_readers() {
    // An admin grant has no route, so the share API's unit tests cover an
    // admin, and tests/server/admit.rs covers a person the admit rule does
    // not name on every route.
    let api = Api::start_with_domain().await;
    let (some, all) = granted(&api).await;
    for (name, opens_some, opens_all) in [
        ("alice", true, true),
        ("bob", true, true),
        ("tess", true, true),
        ("frank", false, true),
        ("gus", false, true),
    ] {
        let cookie = api.session(name).await;
        let token = api.token_for(name).await;
        let mut refused = Vec::new();
        for (id, version, opens) in [
            (some.as_str(), "1", opens_some),
            (&some, "2", opens_some),
            (&some, "3", false),
            (&all, "1", opens_all),
            (&all, "2", opens_all),
            (&all, "3", false),
            (MISSING, "1", false),
            ("not-an-id", "1", false),
        ] {
            let replies = reads(&api, &cookie, &token, id, version).await;
            let found = replies.each_ref().map(|reply| reply.status == 200);
            assert_eq!(found, [opens; 4], "{name} {id} {version}");
            let shown = replies
                .each_ref()
                .map(|reply| reply.body.contains("Sailings"));
            assert_eq!(shown, [opens; 4], "{name} {id} {version}");
            if !opens {
                refused.push(replies.map(|reply| (reply.status, reply.body)));
            }
        }
        // One answer for each refusal, so it does not say which flares exist.
        let first = refused.first().cloned().unwrap();
        assert_eq!(first.each_ref().map(|(status, _)| *status), [404; 4]);
        assert!(refused.iter().all(|answer| *answer == first), "{name}");
    }
}

#[tokio::test]
async fn a_version_that_is_not_a_number_from_one_is_a_bad_query_as_on_the_share_route() {
    let api = Api::start_with_domain().await;
    let (some, _) = granted(&api).await;
    let bob = api.session("bob").await;
    let token = api.token_for("bob").await;
    for version in ["0", "two", "", "-1", "1.0"] {
        let [_, by_cookie, by_token, share] = reads(&api, &bob, &token, &some, version).await;
        for reply in [&by_cookie, &by_token, &share] {
            assert_eq!(
                (reply.status, reply.code().as_deref()),
                (400, Some("flare::requests::bad_query")),
                "{version}: {}",
                reply.body
            );
        }
    }
    // A number above every version is a version the flare does not have.
    let path = format!("/api/shares/{some}/document?version=99999999999");
    let reply = api.browser("GET", &path, &bob).send().await;
    assert_eq!(reply.code().as_deref(), Some("flare::requests::bad_query"));
    let path = format!("/api/shares/{some}/document?version=9");
    let reply = api.browser("GET", &path, &bob).send().await;
    assert_eq!(reply.code().as_deref(), Some("flare::shares::not_found"));
}

#[tokio::test]
async fn a_store_that_does_not_answer_gives_every_reader_a_503_that_a_client_may_ask_again() {
    let api = Api::start_with_domain().await;
    let (some, _) = granted(&api).await;
    let cookie = api.session("bob").await;
    let token = api.token_for("bob").await;
    api.faults.shares.store(true, Ordering::SeqCst);
    let replies = reads(&api, &cookie, &token, &some, "2").await;
    assert_eq!(replies.each_ref().map(|reply| reply.status), [503; 4]);
    let problem = parse(&replies[1]);
    assert_eq!(problem["code"], "flare::shares::unavailable");
    assert_eq!(problem["recovery"]["kind"], "retry");
    api.faults.shares.store(false, Ordering::SeqCst);
    let replies = reads(&api, &cookie, &token, &some, "2").await;
    assert_eq!(replies.each_ref().map(|reply| reply.status), [200; 4]);
}

#[tokio::test]
async fn a_reader_without_access_gets_the_same_answer_on_a_site_that_shows_the_no_access_page() {
    let api = Api::start_asking_owner().await;
    let alice = api.token_for("alice").await;
    let id = api
        .share_markdown(&alice, "Sailings", "One sails.\n", &["bob@example.com"])
        .await;
    let carol = api.session("carol").await;
    let page = api
        .hosted
        .get(&format!("/s/{id}"))
        .cookie(&carol)
        .send()
        .await;
    assert_eq!(page.status, 403, "{}", page.body);
    let refused = api
        .browser("GET", &format!("/api/shares/{id}/document"), &carol)
        .send()
        .await;
    let missing = api
        .browser("GET", &format!("/api/shares/{MISSING}/document"), &carol)
        .send()
        .await;
    assert_eq!(refused.status, 404, "{}", refused.body);
    assert_eq!(
        (refused.status, &refused.body),
        (missing.status, &missing.body)
    );
    assert_eq!(refused.code().as_deref(), Some("flare::shares::not_found"));
    let bob = api.session("bob").await;
    let admitted = api
        .browser("GET", &format!("/api/shares/{id}/document"), &bob)
        .send()
        .await;
    assert_eq!(admitted.status, 200, "{}", admitted.body);
}

/// The file `name` of the examples.
fn example(name: &str) -> String {
    std::fs::read_to_string(format!("{EXAMPLES}/{name}")).unwrap()
}

/// A server where alice shared the example versions with bob, and bob's
/// session and the share's id. Version 1 is a line of its own.
async fn examples() -> (Api, String, String) {
    let api = Api::start().await;
    let alice = api.token_for("alice").await;
    let id = api
        .share_markdown(&alice, "Sailings", "A draft.\n", &["bob@example.com"])
        .await;
    for name in ["version-2.md", "version-3.md"] {
        api.publish("alice", &id, &example(name)).await;
    }
    let bob = api.session("bob").await;
    (api, bob, id)
}

#[tokio::test]
async fn page_holds_the_document_the_api_serves() {
    let (api, bob, id) = examples().await;
    for (query, version) in [("", 3), ("?version=2", 2), ("?version=1", 1)] {
        let page = api.hosted.get(&format!("/s/{id}{query}")).cookie(&bob);
        let page = page.send().await;
        let reply = api
            .browser("GET", &format!("/api/shares/{id}/document{query}"), &bob)
            .send()
            .await;
        assert_eq!((page.status, reply.status), (200, 200), "{}", reply.body);
        let answer = parse(&reply);
        assert_eq!(answer["share"], id.as_str());
        assert_eq!(answer["title"], "Sailings");
        assert_eq!(answer["version"], version);
        assert_eq!(answer["latest"], 3);
        assert_eq!(answer["document"]["format"], "markdown");
        let html = answer["document"]["html"].as_str().unwrap();
        assert!(
            page.body
                .contains(&format!("<div class=\"rendered\">{html}</div>")),
            "{version}: {}",
            page.body
        );
        // The title and the older version's banner are the page's own.
        assert!(!html.contains("The latest is version"), "{html}");
        let cursor = answer["cursor"].as_str().unwrap();
        assert!(
            page.body
                .contains(&format!("data-seen-cursor=\"{cursor}\"")),
            "{cursor}"
        );
    }
}

#[tokio::test]
async fn the_example_answers_the_browser_tests_read_are_the_servers() {
    let (api, bob, id) = examples().await;
    for version in [2, 3] {
        let path = format!("/api/shares/{id}/document?version={version}");
        let mut answer = parse(&api.browser("GET", &path, &bob).send().await).into_value();
        answer["share"] = json!("f1");
        answer["cursor"] = json!("fc1.AAAAAAAAACo");
        let committed: Value =
            serde_json::from_str(&example(&format!("version-{version}.json"))).unwrap();
        assert_eq!(
            answer,
            committed,
            "version {version}:\n{}",
            serde_json::to_string_pretty(&answer).unwrap()
        );
    }
}

#[tokio::test]
async fn the_document_is_never_stored_and_takes_a_cookie_only_from_this_sites_pages() {
    let (api, bob, id) = examples().await;
    let path = format!("/api/shares/{id}/document");
    let own = api.browser("GET", &path, &bob).send().await;
    assert_eq!(own.status, 200, "{}", own.body);
    assert_eq!(own.header("content-type"), Some("application/json"));
    let missing = api.browser("GET", &format!("{path}?version=9"), &bob);
    let missing = missing.send().await;
    assert_eq!(missing.status, 404);
    for reply in [&own, &missing] {
        assert_eq!(reply.header("cache-control"), Some("no-store"));
    }
    let none = api.call("GET", &path, None).send().await;
    assert_eq!(none.status, 401, "{}", none.body);
    assert_eq!(
        none.code().as_deref(),
        Some("flare::tokens::sign_in_needed")
    );
    for site in ["cross-site", "same-site", "none"] {
        let reply = api
            .hosted
            .get(&path)
            .cookie(&bob)
            .header("Sec-Fetch-Site", site)
            .send()
            .await;
        assert_eq!(reply.status, 403, "{site}: {}", reply.body);
        assert!(!reply.body.contains("gust"), "{site}");
    }
}

#[tokio::test]
async fn an_activity_store_that_does_not_answer_leaves_the_cursor_out() {
    let (api, bob, id) = examples().await;
    api.faults.responses.store(true, Ordering::SeqCst);
    let path = format!("/api/shares/{id}/document");
    let reply = api.browser("GET", &path, &bob).send().await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert_eq!(parse(&reply).into_value().get("cursor"), None);
}

/// A table of a few kilobytes whose rows of one cell are each filled out
/// to 1,000 empty cells, which render to over 4 MiB.
fn wide_table() -> String {
    let columns = 1_000;
    let mut text = format!("{}|\n{}|\n", "|a".repeat(columns), "|:-:".repeat(columns));
    text.push_str(&"|b|\n".repeat(200));
    text
}

#[tokio::test]
async fn a_document_that_renders_to_too_much_html_is_refused_with_its_own_code() {
    let api = Api::start().await;
    let alice = api.token_for("alice").await;
    let id = api.share_markdown(&alice, "Wide", &wide_table(), &[]).await;
    let path = format!("/api/shares/{id}/document");
    let answer = api.call("GET", &path, Some(&alice)).send().await;
    assert_eq!(answer.status, 422, "{}", answer.body);
    assert_eq!(
        answer.code().as_deref(),
        Some("flare::documents::too_large")
    );
    let fits = api
        .share_markdown(&alice, "Narrow", "One sails.\n", &[])
        .await;
    let path = format!("/api/shares/{fits}/document");
    let answer = api.call("GET", &path, Some(&alice)).send().await;
    assert_eq!(answer.status, 200, "{}", answer.body);
}

const BOUNDARY: &str = "flare-test-html";

/// Alice's HTML share for bob, uploaded as a multipart form.
async fn html_share(api: &Api, token: &str) -> String {
    let share = json!({
        "title": "Plan",
        "format": "html",
        "content": "",
        "with": ["bob@example.com"],
        "re": [],
    });
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"share\"\r\nContent-Type: application/json\r\n\r\n{share}\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"html\"; filename=\"plan.html\"\r\nContent-Type: text/html\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(b"<!doctype html><title>Plan</title><p>Secret plan</p>\n");
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    let reply = api
        .call("POST", "/api/shares", Some(token))
        .body(&format!("multipart/form-data; boundary={BOUNDARY}"), body)
        .send()
        .await;
    assert_eq!(reply.status, 201, "{}", reply.body);
    parse(&reply)["share"]["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn a_document_answer_carries_no_view_token() {
    let api = Api::start_with_content_host().await;
    let alice = api.token_for("alice").await;
    let id = html_share(&api, &alice).await;
    let bob = api.session("bob").await;
    let page = api.browser("GET", &format!("/s/{id}"), &bob).send().await;
    assert!(page.body.contains("/v/"), "{}", page.body);
    let reply = api
        .browser("GET", &format!("/api/shares/{id}/document"), &bob)
        .send()
        .await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let answer = parse(&reply).into_value();
    assert_eq!(answer["document"], json!({"format": "html"}));
    assert_eq!(answer["title"], "Plan");
    for leak in ["/v/", "content.", "Secret plan", "token"] {
        assert!(!reply.body.contains(leak), "{leak}: {}", reply.body);
    }
}

/// The test's runtime has one thread, which also runs the server. While a
/// document of two diagrams at the size limit is answered, a timer on that
/// thread keeps firing, because the document renders on a blocking thread;
/// the longest pause between its beats is under three quarters of the
/// answer's time. When the render runs on that thread, the pause is the
/// render.
#[tokio::test]
async fn the_thread_that_answers_requests_keeps_running_while_a_document_renders() {
    let api = Api::start().await;
    let alice = api.token_for("alice").await;
    let markdown = crate::reading::long_flowchart().repeat(2);
    let id = api
        .share_markdown(&alice, "Drawn", &markdown, &["bob@example.com"])
        .await;
    let bob = api.session("bob").await;
    let done = std::cell::Cell::new(false);
    let asked = crumbkit_clock::now();
    let answer = async {
        let path = format!("/api/shares/{id}/document");
        let answer = api.browser("GET", &path, &bob).send().await;
        done.set(true);
        (answer, crumbkit_clock::since(asked))
    };
    let beats = async {
        let (mut last, mut longest) = (crumbkit_clock::now(), Duration::ZERO);
        while !done.get() {
            tokio::time::sleep(Duration::from_millis(5)).await;
            longest = longest.max(crumbkit_clock::since(last));
            last = crumbkit_clock::now();
        }
        longest
    };
    let ((answer, took), longest) = tokio::join!(answer, beats);
    assert!(
        longest * 4 < took * 3,
        "the thread stood still for {longest:?} of the answer's {took:?}"
    );
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(answer.body.matches("data-diagram=\\\"drawn\\\"").count(), 2);
}
