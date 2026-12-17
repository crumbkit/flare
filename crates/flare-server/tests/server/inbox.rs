//! The Inbox on the hosted site: `GET /api/inbox`, `PUT /api/seen/<id>`,
//! the `/inbox` page and the reading page's seen marker data. Both API
//! routes take the page's cookie under the comment routes' headers. Each
//! refusal test also shows the admitted case.

use crate::api::{Api, parse};
use serde_json::{Value, json};
use std::sync::atomic::Ordering;

fn code(body: &Value) -> &str {
    body["code"].as_str().unwrap_or_default()
}

/// The value of the attribute `name` in `page`.
fn attribute<'a>(page: &'a str, name: &str) -> &'a str {
    let start = page
        .find(&format!(" {name}=\""))
        .unwrap_or_else(|| panic!("{name} is not on the page: {page}"))
        + name.len()
        + 3;
    let length = page[start..].find('"').unwrap();
    &page[start..start + length]
}

/// Alice's flare shared with bob, with alice's token, bob's session and
/// the flare's id.
async fn shared(api: &Api) -> (String, String, String) {
    let alice = api.token_for("alice").await;
    let flare = api.share(&alice, "Plan", &["bob@example.com"], &[]).await;
    let bob = api.session("bob").await;
    (alice, bob, flare)
}

async fn inbox(api: &Api, cookie: &str) -> (u16, Value) {
    let reply = api.browser("GET", "/api/inbox", cookie).send().await;
    (reply.status, parse(&reply))
}

async fn seen(api: &Api, cookie: &str, flare: &str, body: &Value) -> (u16, Value) {
    let reply = api
        .browser("PUT", &format!("/api/seen/{flare}"), cookie)
        .body("application/json", body.to_string().into_bytes())
        .send()
        .await;
    (reply.status, parse(&reply))
}

/// Opens the reading page of `flare` with `cookie`, as the reader's
/// browser does, and stores the marker the page names.
async fn open(api: &Api, cookie: &str, flare: &str) -> Value {
    let page = api
        .hosted
        .get(&format!("/s/{flare}"))
        .cookie(cookie)
        .send()
        .await;
    assert_eq!(page.status, 200, "{}", page.body);
    assert_eq!(attribute(&page.body, "data-seen-flare"), flare);
    let marker = json!({
        "cursor": attribute(&page.body, "data-seen-cursor"),
        "version": attribute(&page.body, "data-seen-version").parse::<u32>().unwrap(),
    });
    let (status, stored) = seen(api, cookie, flare, &marker).await;
    assert_eq!(status, 200, "{stored}");
    stored
}

#[tokio::test]
async fn a_flare_shared_with_the_reader_is_a_new_share_until_its_page_is_opened() {
    let api = Api::start().await;
    let (_alice, bob, flare) = shared(&api).await;
    let (status, list) = inbox(&api, &bob).await;
    assert_eq!(status, 200, "{list}");
    assert_eq!(list["more"], false);
    let row = &list["items"][0];
    assert_eq!(row["id"], flare.as_str());
    assert_eq!(row["title"], "Plan");
    assert_eq!(row["format"], "markdown");
    assert_eq!(row["owner"], "alice@example.com");
    assert_eq!(row["version"], 1);
    assert_eq!(row["new"], json!({"kind": "share"}));
    assert_eq!(row["comments"], 0);
    assert!(row.get("team").is_none(), "{row}");
    assert!(row["at"].as_str().unwrap().ends_with('Z'));
    open(&api, &bob, &flare).await;
    let (_, after) = inbox(&api, &bob).await;
    assert!(after["items"][0].get("new").is_none(), "{after}");
}

#[tokio::test]
async fn a_comment_by_someone_else_after_the_page_was_opened_makes_the_row_new_and_the_readers_own_does_not()
 {
    let api = Api::start().await;
    let (alice, bob, flare) = shared(&api).await;
    open(&api, &bob, &flare).await;
    let comment = json!({"flare": flare, "body": "Mine", "key": "own"});
    let reply = api
        .browser("POST", "/api/comments", &bob)
        .body("application/json", comment.to_string().into_bytes())
        .send()
        .await;
    assert_eq!(reply.status, 201, "{}", reply.body);
    let (_, own) = inbox(&api, &bob).await;
    assert!(own["items"][0].get("new").is_none(), "{own}");
    assert_eq!(own["items"][0]["comments"], 1);
    let (status, _) = api
        .json(
            "POST",
            "/api/comments",
            Some(&alice),
            json!({"flare": flare, "body": "Theirs", "key": "theirs"}),
        )
        .await;
    assert_eq!(status, 201);
    let (_, theirs) = inbox(&api, &bob).await;
    assert_eq!(
        theirs["items"][0]["new"],
        json!({"kind": "comments", "count": 1})
    );
    assert!(theirs["items"][0].get("new_comments").is_none(), "{theirs}");
    assert_eq!(theirs["items"][0]["comments"], 2);
}

#[tokio::test]
async fn the_inbox_lists_a_team_share_by_its_team_and_leaves_out_one_open_to_everyone() {
    let api = Api::start_with_domain().await;
    let alice = api.token_for("alice").await;
    let (status, _) = api
        .json(
            "POST",
            "/api/teams",
            Some(&alice),
            json!({"name": "design"}),
        )
        .await;
    assert_eq!(status, 201);
    let (status, _) = api
        .json(
            "POST",
            "/api/teams/design/members",
            Some(&alice),
            json!({"with": ["bob@example.com"]}),
        )
        .await;
    assert_eq!(status, 200);
    let team = api.share(&alice, "Team plan", &["team:design"], &[]).await;
    let open_to_all = api.share(&alice, "Note", &[], &[]).await;
    let (status, granted) = api
        .json(
            "POST",
            &format!("/api/grants/{open_to_all}"),
            Some(&alice),
            json!({"with": ["everyone"]}),
        )
        .await;
    assert_eq!(status, 200, "{granted}");
    let bob = api.session("bob").await;
    let (status, list) = inbox(&api, &bob).await;
    assert_eq!(status, 200, "{list}");
    let rows = list["items"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{list}");
    assert_eq!(rows[0]["id"], team.as_str());
    assert_eq!(rows[0]["team"], "design");
}

#[tokio::test]
async fn both_routes_take_the_session_cookie_only_with_the_headers_a_page_of_this_site_sends() {
    let api = Api::start().await;
    let (_alice, bob, flare) = shared(&api).await;
    let marker = json!({"cursor": "fc1.AAAAAAAAAAE", "version": 1}).to_string();
    for (method, path) in [
        ("GET", "/api/inbox".to_owned()),
        ("PUT", format!("/api/seen/{flare}")),
    ] {
        for site in [None, Some("cross-site")] {
            let mut call = api
                .hosted
                .request(method, &path)
                .cookie(&bob)
                .body("application/json", marker.clone().into_bytes());
            if let Some(site) = site {
                call = call.header("Sec-Fetch-Site", site);
            }
            let reply = call.send().await;
            assert_eq!(
                (reply.status, reply.code()),
                (403, Some("flare::requests::wrong_origin".to_owned())),
                "{method} {path} {site:?}"
            );
        }
        let reply = api
            .browser(method, &path, &bob)
            .body("application/json", marker.clone().into_bytes())
            .send()
            .await;
        assert_eq!(reply.status, 200, "{method} {path}: {}", reply.body);
    }
}

#[tokio::test]
async fn a_seen_write_for_a_flare_the_reader_cannot_open_answers_as_a_missing_flare_does() {
    let api = Api::start().await;
    let (_alice, bob, flare) = shared(&api).await;
    let dan = api.session("dan").await;
    let marker = json!({"cursor": "fc1.AAAAAAAAAAE", "version": 1});
    let (refused_status, refused) = seen(&api, &dan, &flare, &marker).await;
    let (missing_status, missing) = seen(&api, &dan, &"0".repeat(32), &marker).await;
    assert_eq!(
        (refused_status, code(&refused)),
        (404, "flare::shares::not_found")
    );
    assert_eq!((missing_status, &missing), (refused_status, &refused));
    let (status, _) = seen(&api, &bob, &flare, &marker).await;
    assert_eq!(status, 200);
}

#[tokio::test]
async fn a_marker_past_the_head_or_the_latest_version_is_kept_at_them_and_an_older_one_changes_nothing()
 {
    let api = Api::start().await;
    let (_alice, bob, flare) = shared(&api).await;
    let opened = open(&api, &bob, &flare).await;
    let far = json!({"cursor": "fc1.__________8", "version": 99});
    let (status, clamped) = seen(&api, &bob, &flare, &far).await;
    assert_eq!(status, 200, "{clamped}");
    assert_eq!(clamped, opened);
    let older = json!({"cursor": "fc1.AAAAAAAAAAA", "version": 1});
    let (status, kept) = seen(&api, &bob, &flare, &older).await;
    assert_eq!((status, &kept), (200, &opened));
    let (status, bad) = seen(&api, &bob, &flare, &json!({"cursor": "x", "version": 1})).await;
    assert_eq!((status, code(&bad)), (400, "flare::activity::bad_cursor"));
}

#[tokio::test]
async fn reading_the_inbox_writes_no_marker() {
    let api = Api::start().await;
    let (_alice, bob, _flare) = shared(&api).await;
    for _ in 0..2 {
        let (status, list) = inbox(&api, &bob).await;
        assert_eq!(
            (status, &list["items"][0]["new"]),
            (200, &json!({"kind": "share"}))
        );
    }
}

#[tokio::test]
async fn a_seen_store_that_does_not_answer_gives_503_on_both_routes_and_answers_again_after() {
    let api = Api::start().await;
    let (_alice, bob, flare) = shared(&api).await;
    let marker = json!({"cursor": "fc1.AAAAAAAAAAE", "version": 1});
    api.faults.seen.store(true, Ordering::SeqCst);
    let (listed, failed) = inbox(&api, &bob).await;
    let (marked, unmarked) = seen(&api, &bob, &flare, &marker).await;
    api.faults.seen.store(false, Ordering::SeqCst);
    assert_eq!((listed, code(&failed)), (503, "flare::inbox::unavailable"));
    assert!(failed.get("items").is_none());
    assert_eq!(
        (marked, code(&unmarked)),
        (503, "flare::markers::unavailable")
    );
    assert_eq!(inbox(&api, &bob).await.0, 200);
    assert_eq!(seen(&api, &bob, &flare, &marker).await.0, 200);
}

#[tokio::test]
async fn a_response_store_that_does_not_answer_fails_the_whole_inbox() {
    let api = Api::start().await;
    let (_alice, bob, _flare) = shared(&api).await;
    api.faults.responses.store(true, Ordering::SeqCst);
    let (status, failed) = inbox(&api, &bob).await;
    api.faults.responses.store(false, Ordering::SeqCst);
    assert_eq!((status, code(&failed)), (503, "flare::inbox::unavailable"));
    assert_eq!(inbox(&api, &bob).await.0, 200);
}

#[tokio::test]
async fn the_inbox_page_names_it_in_the_header_and_the_hosted_root_leads_there() {
    let api = Api::start().await;
    let (_alice, bob, flare) = shared(&api).await;
    let page = api.hosted.get("/inbox").cookie(&bob).send().await;
    assert_eq!(page.status, 200, "{}", page.body);
    assert!(page.body.contains("<title>Inbox - flare</title>"));
    assert!(
        page.body
            .contains("<a class=\"on\" href=\"/inbox\" aria-current=\"page\">Inbox")
    );
    assert!(page.body.contains("id=\"inbox\""));
    assert!(page.body.contains("<a href=\"/mine\">Shared by me</a>"));
    let signed_out = api.hosted.get("/inbox").send().await;
    assert_eq!(signed_out.status, 401);
    let root = api.hosted.get("/").cookie(&bob).send().await;
    assert_eq!(root.status, 303);
    assert_eq!(root.header("location"), Some("/inbox"));
    let reading = api
        .hosted
        .get(&format!("/s/{flare}"))
        .cookie(&bob)
        .send()
        .await;
    assert!(
        reading
            .body
            .contains("<nav aria-label=\"Flare\"><a href=\"/inbox\">Inbox</a><a href=\"/mine\">Shared by me</a></nav>"),
        "{}",
        reading.body
    );
}

#[tokio::test]
async fn the_reading_page_of_an_older_version_names_that_version_for_the_marker() {
    let api = Api::start().await;
    let (_alice, bob, flare) = shared(&api).await;
    api.publish("alice", &flare, "# Plan\n\nAgain.\n").await;
    let page = api
        .hosted
        .get(&format!("/s/{flare}?version=1"))
        .cookie(&bob)
        .send()
        .await;
    assert_eq!(attribute(&page.body, "data-seen-version"), "1");
    let latest = api
        .hosted
        .get(&format!("/s/{flare}"))
        .cookie(&bob)
        .send()
        .await;
    assert_eq!(attribute(&latest.body, "data-seen-version"), "2");
}

/// The Inbox journey of `ui/flare/tests/acceptance/inbox.spec.ts`, run in
/// Chromium and WebKit against this server and its memory stores, which the
/// browser reaches through a TLS front. alice shares a page with bob for
/// each of the journey's six projects, so no project reads another's
/// marker, and each one's session cookie stands for their sign-in in the
/// browser. `FLARE_INBOX_JOURNEY` names the `ui/flare` directory; with it
/// unset the test only checks that the Inbox page holds the place its
/// script draws in.
#[tokio::test(flavor = "multi_thread")]
async fn a_reader_sees_a_new_share_clear_after_opening_it_and_a_new_comment_in_a_browser() {
    let api = Api::start_behind_tls().await;
    let alice_token = api.token_for("alice").await;
    let title = "Weather holds for the island ferry";
    let mut shares = Vec::new();
    for project in [
        "light",
        "dark",
        "phone",
        "webkit-light",
        "webkit-dark",
        "webkit-phone",
    ] {
        let flare = api
            .share(
                &alice_token,
                &format!("{title} ({project})"),
                &["bob@example.com"],
                &[],
            )
            .await;
        shares.push(format!("{project}:{flare}"));
    }
    let alice = api.session("alice").await;
    let bob = api.session("bob").await;
    let page = api.hosted.get("/inbox").cookie(&bob).send().await;
    assert!(page.body.contains("id=\"inbox\""), "{}", page.body);
    #[expect(
        clippy::disallowed_methods,
        reason = "CI names the ui/flare directory for the journey this test starts"
    )]
    let Some(ui) = std::env::var_os("FLARE_INBOX_JOURNEY") else {
        return;
    };
    let origin = api.hosted.origin.clone();
    let status = tokio::task::block_in_place(|| {
        #[expect(
            clippy::disallowed_methods,
            reason = "the test runs Playwright, which drives a browser against this server, and waits for it to exit"
        )]
        std::process::Command::new("pnpm")
            .args(["exec", "playwright", "test", "tests/acceptance/inbox.spec.ts"])
            .current_dir(ui)
            .env("FLARE_JOURNEY_ORIGIN", &origin)
            .env("FLARE_JOURNEY_COOKIE", &bob)
            .env("FLARE_JOURNEY_SHARER_COOKIE", &alice)
            .env("FLARE_JOURNEY_SHARES", shares.join(","))
            .env("FLARE_JOURNEY_TITLE", title)
            .status()
    })
    .unwrap();
    assert!(status.success(), "the Inbox journey failed: {status}");
}
