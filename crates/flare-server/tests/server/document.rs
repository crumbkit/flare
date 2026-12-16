//! `GET /api/shares/{id}/document`: who may read it, what it holds beside
//! the reading page of the same version, and each refusal. Each refusal
//! test also shows the admitted case.

use crate::api::{Api, parse};
use crate::harness::Reply;
use flare_auth_oidc::{Admit, AllowEntry, AllowList, Reach};
use flare_core::Email;
use serde_json::{Value, json};
use std::sync::atomic::Ordering;

/// The documents that the browser tests read, and the answers for them.
const EXAMPLES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../ui/flare/tests/fixtures/document"
);

/// An admit rule that lists `names` at example.com.
fn listing(names: &[&str]) -> Admit {
    let entries = names
        .iter()
        .map(|name| {
            let email = Email::try_from(format!("{name}@example.com").as_str()).unwrap();
            AllowEntry::new(
                email.clone().into(),
                email.principal_id(),
                Reach::Everything,
            )
        })
        .collect();
    Admit::Emails(AllowList::new(entries).unwrap())
}

/// The reply of each way to read version `version` of share `id`, for the
/// person of `cookie` and `token`: the reading page, the comparison of the
/// version with the first, the document with the cookie and with the token,
/// and the share.
async fn reads(api: &Api, cookie: &str, token: &str, id: &str, version: &str) -> [Reply; 5] {
    let page = format!("/s/{id}?version={version}");
    let compare = format!("/s/{id}/compare?from=1&to={version}");
    let document = format!("/api/shares/{id}/document?version={version}");
    let share = format!("/api/shares/{id}?version={version}");
    [
        api.hosted.get(&page).cookie(cookie).send().await,
        api.hosted.get(&compare).cookie(cookie).send().await,
        api.browser("GET", &document, cookie).send().await,
        api.call("GET", &document, Some(token)).send().await,
        api.call("GET", &share, Some(token)).send().await,
    ]
}

/// Alice's two shares of two versions each: one granted to bob, frank, rita
/// and the team design, whose member is tess, with frank's grant revoked
/// again, and one granted to everyone.
async fn granted(api: &Api) -> (String, String) {
    let alice = api.token_for("alice").await;
    for (path, body) in [
        ("/api/teams", json!({"name": "design"})),
        (
            "/api/teams/design/members",
            json!({"members": ["tess@example.com"]}),
        ),
    ] {
        let (status, answer) = api.json("POST", path, Some(&alice), body).await;
        assert!(status < 300, "{path}: {answer}");
    }
    let with = [
        "bob@example.com",
        "frank@example.com",
        "rita@example.com",
        "team:design",
    ];
    let some = api
        .share_markdown(&alice, "Sailings", "One sails.\n", &with)
        .await;
    api.publish("alice", &some, "Two sail.\n").await;
    let revoked = api
        .json(
            "DELETE",
            &format!("/api/grants/{some}"),
            Some(&alice),
            json!({"with": ["frank@example.com"]}),
        )
        .await;
    assert_eq!(revoked.0, 200, "{}", revoked.1);
    let all = api
        .share_markdown(&alice, "Sailings", "One sails.\n", &["everyone"])
        .await;
    api.publish("alice", &all, "Two sail.\n").await;
    (some, all)
}

#[tokio::test]
async fn page_and_document_admit_the_same_readers() {
    // Rita signed in and holds a grant, and the site's rule does not name
    // her any more. An admin's grant has no route, so the share API's unit
    // tests cover an admin.
    let rule = listing(&["alice", "bob", "tess", "frank", "gus"]);
    let api = Api::start_admitting(rule).await;
    let (some, all) = granted(&api).await;
    let missing = "00000000000000000000000000000000".to_owned();
    for (name, opens_some, opens_all) in [
        ("alice", true, true),
        ("bob", true, true),
        ("tess", true, true),
        ("frank", false, true),
        ("gus", false, true),
        ("rita", false, false),
    ] {
        let cookie = api.session(name).await;
        let token = api.token_for(name).await;
        let mut refused = Vec::new();
        for (id, version, opens) in [
            (&some, "1", opens_some),
            (&some, "2", opens_some),
            (&some, "3", false),
            (&some, "0", false),
            (&all, "1", opens_all),
            (&all, "2", opens_all),
            (&all, "3", false),
            (&missing, "1", false),
            (&"not-an-id".to_owned(), "1", false),
        ] {
            let replies = reads(&api, &cookie, &token, id, version).await;
            let found = replies.each_ref().map(|reply| reply.status == 200);
            assert_eq!(found, [opens; 5], "{name} {id} {version}");
            let shown = replies
                .each_ref()
                .map(|reply| reply.body.contains("Sailings"));
            assert_eq!(shown, [opens; 5], "{name} {id} {version}");
            if !opens {
                refused.push(replies.map(|reply| (reply.status, reply.body)));
            }
        }
        // One answer for each refusal, so it does not say which flares exist.
        let first = refused.first().cloned().unwrap();
        let expected = if name == "rita" {
            [403, 403, 401, 401, 401]
        } else {
            [404; 5]
        };
        assert_eq!(first.each_ref().map(|(status, _)| *status), expected);
        assert!(refused.iter().all(|answer| *answer == first), "{name}");
    }
}

#[tokio::test]
async fn a_store_that_does_not_answer_gives_every_reader_a_503_that_a_client_may_ask_again() {
    let api = Api::start_admitting(listing(&["alice", "tess"])).await;
    let (some, _) = granted(&api).await;
    let cookie = api.session("alice").await;
    let token = api.token_for("alice").await;
    api.faults.shares.store(true, Ordering::SeqCst);
    let replies = reads(&api, &cookie, &token, &some, "2").await;
    assert_eq!(replies.each_ref().map(|reply| reply.status), [503; 5]);
    let problem = parse(&replies[2]);
    assert_eq!(problem["code"], "flare::shares::unavailable");
    assert_eq!(problem["recovery"]["kind"], "retry");
    api.faults.shares.store(false, Ordering::SeqCst);
    let replies = reads(&api, &cookie, &token, &some, "2").await;
    assert_eq!(replies.each_ref().map(|reply| reply.status), [200; 5]);
}

/// The HTML that the reading page `page` holds between its rendered
/// element's tags.
fn rendered(page: &str) -> &str {
    let (_, rest) = page.split_once("<div class=\"rendered\">").unwrap();
    let (article, _) = rest.split_once("</article>").unwrap();
    article.strip_suffix("</div>\n").unwrap()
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
        assert_eq!(rendered(&page.body), html);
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
        let mut answer = parse(&api.browser("GET", &path, &bob).send().await);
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
        assert_eq!(reply.header("cache-control"), Some("private, no-store"));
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
        assert!(!reply.body.contains("gust"));
    }
}

#[tokio::test]
async fn a_version_that_is_not_a_number_is_a_bad_query() {
    let (api, bob, id) = examples().await;
    for version in ["two", "", "-1", "1.0"] {
        let path = format!("/api/shares/{id}/document?version={version}");
        let reply = api.browser("GET", &path, &bob).send().await;
        assert_eq!(
            (reply.status, reply.code().as_deref()),
            (400, Some("flare::requests::bad_query")),
            "{version}"
        );
    }
    // A number above every version is a version the flare does not have.
    let path = format!("/api/shares/{id}/document?version=99999999999");
    let reply = api.browser("GET", &path, &bob).send().await;
    assert_eq!(reply.code().as_deref(), Some("flare::shares::not_found"));
}

#[tokio::test]
async fn an_activity_store_that_does_not_answer_leaves_the_cursor_out() {
    let (api, bob, id) = examples().await;
    api.faults.responses.store(true, Ordering::SeqCst);
    let path = format!("/api/shares/{id}/document");
    let reply = api.browser("GET", &path, &bob).send().await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert_eq!(parse(&reply).get("cursor"), None);
}

#[tokio::test]
async fn a_document_that_renders_to_too_much_html_gives_the_page_and_the_api_one_reason() {
    let api = Api::start().await;
    let alice = api.token_for("alice").await;
    let id = api.share_markdown(&alice, "Wide", &wide_table(), &[]).await;
    let cookie = api.session("alice").await;
    let page = api.hosted.get(&format!("/s/{id}")).cookie(&cookie);
    let page = page.send().await;
    let path = format!("/api/shares/{id}/document");
    let answer = api.call("GET", &path, Some(&alice)).send().await;
    assert_eq!((page.status, answer.status), (422, 422), "{}", answer.body);
    assert_eq!(page.code().as_deref(), Some("documents::too_large"));
    let problem = parse(&answer);
    assert_eq!(problem["code"], "flare::documents::too_large");
    assert!(page.body.contains(problem["title"].as_str().unwrap()));
}

/// A table of a few kilobytes whose missing cells render to over 4 MiB.
fn wide_table() -> String {
    let columns = 1_000;
    let mut text = format!("{}|\n{}|\n", "|a".repeat(columns), "|:-:".repeat(columns));
    text.push_str(&"|\n".repeat(200));
    text
}

/// Every signed-in page of the hosted site, which `routes/tests.rs` checks
/// against the route table.
fn signed_in_pages(id: &str) -> [(&'static str, String); 9] {
    [
        ("GET", "/".to_owned()),
        ("POST", format!("/s/{id}/access")),
        ("GET", format!("/s/{id}/compare?from=1&to=2")),
        ("GET", format!("/s/{id}")),
        ("GET", "/inbox".to_owned()),
        ("GET", "/mine".to_owned()),
        ("GET", "/flare/usage".to_owned()),
        ("GET", "/flare/".to_owned()),
        ("GET", "/pages/home".to_owned()),
    ]
}

#[tokio::test]
async fn a_signed_in_person_the_admit_rule_no_longer_names_is_refused_on_every_page() {
    let api = Api::start_admitting_with_usage(listing(&["alice", "bob", "tess"])).await;
    let (some, all) = granted(&api).await;
    let rita = api.session("rita").await;
    let bob = api.session("bob").await;
    for id in [&some, &all] {
        for (method, path) in signed_in_pages(id) {
            let refused = api.browser(method, &path, &rita).send().await;
            assert_eq!(
                (refused.status, refused.code().as_deref()),
                (403, Some("auth::not_admitted")),
                "{method} {path}: {}",
                refused.body
            );
            let admitted = api.browser(method, &path, &bob).send().await;
            assert_ne!(admitted.status, 403, "{method} {path}: {}", admitted.body);
        }
    }
}
