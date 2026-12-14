//! The Shared by me page on the hosted site: `GET /mine` and its
//! `?after=<cursor>` pages, drawn on the server, whose only script is the
//! header menus' script when the build embedded it. Each
//! refusal test also shows the admitted case.

use crate::api::Api;
use crate::harness::Reply;
use std::sync::atomic::Ordering;

async fn mine(api: &Api, cookie: &str, path: &str) -> Reply {
    api.hosted.get(path).cookie(cookie).send().await
}

/// The ids each row's title links to, in page order.
fn linked(page: &str) -> Vec<String> {
    page.split("<a class=\"item-title\" href=\"/s/")
        .skip(1)
        .filter_map(|rest| rest.split_once('"').map(|(id, _)| id.to_owned()))
        .collect()
}

/// The path of the "Show the next 50" link, when the page has one.
fn next(page: &str) -> Option<String> {
    let (before, _) = page.split_once("\">Show the next 50</a>")?;
    let (_, href) = before.rsplit_once("href=\"")?;
    Some(href.replace("&amp;", "&"))
}

#[tokio::test]
async fn an_owner_of_120_flares_pages_through_50_50_and_20_newest_first_with_links_only_on_the_first_two()
 {
    let api = Api::start().await;
    let ids = api.own("alice", 120).await;
    let alice = api.session("alice").await;
    let mut walked = Vec::new();
    let mut sizes = Vec::new();
    let mut path = Some(String::from("/mine"));
    while let Some(at) = path {
        let page = mine(&api, &alice, &at).await;
        assert_eq!(page.status, 200, "{}", page.body);
        assert!(page.body.contains("You have shared 120 flares."), "{at}");
        assert!(
            page.body.matches("<script").count()
                <= usize::from(page.body.contains("/flare/assets/menus-")),
            "{at}"
        );
        let rows = linked(&page.body);
        sizes.push(rows.len());
        walked.extend(rows);
        path = next(&page.body);
        if let Some(link) = &path {
            assert!(link.starts_with("/mine?after="), "{link}");
        }
    }
    assert_eq!(sizes, [50, 50, 20]);
    let newest_first: Vec<String> = ids.into_iter().rev().collect();
    assert_eq!(walked, newest_first);
}

#[tokio::test]
async fn a_flare_with_a_newer_version_keeps_its_place_and_shows_the_latest_version() {
    let api = Api::start().await;
    let ids = api.own("alice", 3).await;
    let oldest = &ids[0];
    api.publish("alice", oldest, "# Flare\n\nAgain.\n").await;
    let alice = api.session("alice").await;
    let page = mine(&api, &alice, "/mine").await;
    let order: Vec<String> = ids.iter().rev().cloned().collect();
    assert_eq!(linked(&page.body), order);
    let last = page.body.rsplit_once("<li class=\"item\">").unwrap().1;
    assert!(last.contains("<span>version 2</span>"), "{last}");
    assert!(last.contains("first shared <time"), "{last}");
}

#[tokio::test]
async fn another_persons_flares_never_appear_and_the_owner_sees_their_own() {
    let api = Api::start().await;
    let bobs = api.own("bob", 2).await;
    let alices = api.own("alice", 3).await;
    let alice = api.session("alice").await;
    let page = mine(&api, &alice, "/mine").await;
    let rows = linked(&page.body);
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|id| alices.contains(id)), "{rows:?}");
    assert!(bobs.iter().all(|id| !rows.contains(id)), "{rows:?}");
    assert!(page.body.contains("You have shared 3 flares."));
}

#[tokio::test]
async fn an_owner_of_no_flare_sees_the_empty_message_and_the_share_command() {
    let api = Api::start().await;
    api.own("alice", 1).await;
    let bob = api.session("bob").await;
    let page = mine(&api, &bob, "/mine").await;
    assert_eq!(page.status, 200, "{}", page.body);
    assert!(page.body.contains("You have not shared a flare yet."));
    assert!(
        page.body
            .contains("flare share &lt;file&gt; --with &lt;address&gt;")
    );
    assert!(!page.body.contains("You have shared"));
}

#[tokio::test]
async fn a_shared_with_me_cursor_a_malformed_one_or_two_gives_the_out_of_date_page_and_a_mine_cursor_reads()
 {
    let api = Api::start().await;
    api.own("alice", 51).await;
    let alice = api.session("alice").await;
    let first = mine(&api, &alice, "/mine").await;
    let good = next(&first.body).unwrap();
    let with_me = flare_contract::ShareCursor::from_hex(
        flare_contract::ListScope::WithMe,
        1_795_000_010,
        "0123456789abcdef0123456789abcdef",
    )
    .unwrap()
    .to_string();
    let doubled = format!("{good}&{}", good.trim_start_matches("/mine?"));
    for path in [
        format!("/mine?after={with_me}"),
        String::from("/mine?after=not-a-cursor"),
        doubled,
        String::from("/mine?page=2"),
    ] {
        let page = mine(&api, &alice, &path).await;
        assert_eq!(page.status, 400, "{path}: {}", page.body);
        assert!(
            page.body.contains("This list link is out of date"),
            "{path}: {}",
            page.body
        );
        assert!(
            page.body
                .contains("<a href=\"/mine\">Open the first page of Shared by me</a>"),
            "{}",
            page.body
        );
        assert!(page.body.contains("request::bad_query"), "{}", page.body);
    }
    let second = mine(&api, &alice, &good).await;
    assert_eq!(second.status, 200, "{}", second.body);
    assert_eq!(linked(&second.body).len(), 1);
    assert_eq!(next(&second.body), None);
}

#[tokio::test]
async fn a_share_store_that_does_not_answer_gives_the_retry_page_naming_the_url_and_answers_again_after()
 {
    let api = Api::start().await;
    api.own("alice", 51).await;
    let alice = api.session("alice").await;
    let first = mine(&api, &alice, "/mine").await;
    let second = next(&first.body).unwrap();
    api.faults.shares.store(true, Ordering::SeqCst);
    let failed = mine(&api, &alice, &second).await;
    api.faults.shares.store(false, Ordering::SeqCst);
    assert_eq!(failed.status, 503, "{}", failed.body);
    assert!(
        failed.body.contains("shares::unavailable"),
        "{}",
        failed.body
    );
    assert!(
        failed
            .body
            .contains(&format!("<a href=\"{second}\">Retry</a>")),
        "{}",
        failed.body
    );
    assert_eq!(mine(&api, &alice, &second).await.status, 200);
}

#[tokio::test]
async fn a_browser_with_no_session_is_asked_to_sign_in_and_a_signed_in_one_sees_the_page() {
    let api = Api::start().await;
    api.own("alice", 1).await;
    let signed_out = api.hosted.get("/mine").send().await;
    assert_eq!(signed_out.status, 401, "{}", signed_out.body);
    assert!(!signed_out.body.contains("Flare 0"));
    let alice = api.session("alice").await;
    assert_eq!(mine(&api, &alice, "/mine").await.status, 200);
}

#[tokio::test]
async fn opening_the_page_changes_no_share() {
    let api = Api::start().await;
    let token = api.token_for("alice").await;
    api.own("alice", 3).await;
    let alice = api.session("alice").await;
    let (_, before) = api
        .read("GET", "/api/shares?scope=mine", Some(&token))
        .await;
    for _ in 0..2 {
        assert_eq!(mine(&api, &alice, "/mine").await.status, 200);
    }
    let (_, after) = api
        .read("GET", "/api/shares?scope=mine", Some(&token))
        .await;
    assert_eq!(before, after);
}

#[tokio::test]
async fn the_reading_page_and_the_inbox_link_to_shared_by_me_and_the_page_marks_itself_current() {
    let api = Api::start().await;
    let token = api.token_for("alice").await;
    let flare = api.share(&token, "Plan", &["bob@example.com"], &[]).await;
    let bob = api.session("bob").await;
    let reading = mine(&api, &bob, &format!("/s/{flare}")).await;
    let inbox = mine(&api, &bob, "/inbox").await;
    for page in [&reading, &inbox] {
        assert!(
            page.body.contains("<a href=\"/mine\">Shared by me</a>"),
            "{}",
            page.body
        );
    }
    let own = mine(&api, &bob, "/mine").await;
    assert!(
        own.body
            .contains("<a class=\"on\" href=\"/mine\" aria-current=\"page\">Shared by me</a>"),
        "{}",
        own.body
    );
}

/// The Shared by me journey of `ui/flare/tests/acceptance/mine.spec.ts`,
/// run in Chromium and WebKit against this server and its memory stores,
/// which the browser reaches through a TLS front, in the journey's light,
/// dark and phone projects. alice owns 51 flares, and her session cookie
/// stands for her sign-in in the browser. `FLARE_MINE_JOURNEY` names the
/// `ui/flare` directory; with it unset the test only checks that the first
/// page holds 50 rows.
#[tokio::test(flavor = "multi_thread")]
async fn an_owner_of_51_flares_follows_show_the_next_50_to_the_oldest_in_a_browser() {
    let api = Api::start_behind_tls().await;
    api.own("alice", 51).await;
    let alice = api.session("alice").await;
    let page = mine(&api, &alice, "/mine").await;
    assert_eq!(linked(&page.body).len(), 50, "{}", page.body);
    #[expect(
        clippy::disallowed_methods,
        reason = "CI names the ui/flare directory for the journey this test starts"
    )]
    let Some(ui) = std::env::var_os("FLARE_MINE_JOURNEY") else {
        return;
    };
    let origin = api.hosted.origin.clone();
    let status = tokio::task::block_in_place(|| {
        #[expect(
            clippy::disallowed_methods,
            reason = "the test runs Playwright, which drives a browser against this server, and waits for it to exit"
        )]
        std::process::Command::new("pnpm")
            .args(["exec", "playwright", "test", "tests/acceptance/mine.spec.ts"])
            .current_dir(ui)
            .env("FLARE_JOURNEY_ORIGIN", &origin)
            .env("FLARE_JOURNEY_COOKIE", &alice)
            .status()
    })
    .unwrap();
    assert!(
        status.success(),
        "the Shared by me journey failed: {status}"
    );
}
