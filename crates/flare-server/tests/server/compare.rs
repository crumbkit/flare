//! The version picker and the older-version banner on the reading page,
//! and the compare page at `/s/<id>/compare?from=<a>&to=<b>`, against
//! artboards 08 to 15 of the signed Flare page mockups. Each refusal test
//! also shows the admitted case.

use crate::api::Api;
use crate::harness::Reply;
use std::sync::atomic::Ordering;

const TITLE: &str = "Release notes for 0.9";

/// The four versions alice publishes. Version 4 changes one word of
/// version 2's paragraph, adds a sentence and changes a table cell.
const VERSIONS: [&str; 4] = [
    "# Release notes for 0.9\n\nThis release moves search to the new index.\n",
    "# Release notes for 0.9\n\nThis release moves search to the new index and keeps the old export format.\n\n| Service | Memory |\n| --- | --- |\n| indexer | 512 MB |\n",
    "# Release notes for 0.9\n\nThis release moves search to the new index and keeps the old export format.\n\n| Service | Memory |\n| --- | --- |\n| indexer | 768 MB |\n",
    "# Release notes for 0.9\n\nThis release moves search to the new index and drops the old export format. Run flare migrate once.\n\n| Service | Memory |\n| --- | --- |\n| indexer | 1024 MB |\n",
];

/// A server where alice shared four versions with bob, bob's session and
/// the share's id.
async fn four_versions() -> (Api, String, String) {
    four_versions_on(Api::start().await).await
}

/// [`four_versions`] on the server `api`.
async fn four_versions_on(api: Api) -> (Api, String, String) {
    let token = api.token_for("alice").await;
    let id = api
        .share_markdown(&token, TITLE, VERSIONS[0], &["bob@example.com"])
        .await;
    for markdown in &VERSIONS[1..] {
        api.publish("alice", &id, markdown).await;
    }
    let bob = api.session("bob").await;
    (api, bob, id)
}

/// Version 1 of the share that [`fifteen_versions`] makes: a title heading,
/// four paragraphs, a changed one, three more and a last changed one.
const LONG_FIRST: &str = "# Ferry timetable\n\nThe ferry leaves at nine.\n\nIt calls at two islands.\n\nTickets are sold on board.\n\nBikes travel free.\n\nThe ferry keeps sailing.\n\nDogs travel on a lead.\n\nThe cafe opens at ten.\n\nSeats are not booked.\n\nThe last ferry ends the day.\n";

/// The last version of that share, which inserts words in the two changed
/// paragraphs.
const LONG_LAST: &str = "# Ferry timetable\n\nThe ferry leaves at nine.\n\nIt calls at two islands.\n\nTickets are sold on board.\n\nBikes travel free.\n\nThe ferry keeps sailing on time.\n\nDogs travel on a lead.\n\nThe cafe opens at ten.\n\nSeats are not booked.\n\nThe last ferry ends the day early.\n";

/// A share alice made with bob that has 15 versions: [`LONG_FIRST`], then
/// 13 copies of it, then [`LONG_LAST`]. Returns its id.
async fn fifteen_versions(api: &Api) -> String {
    let token = api.token_for("alice").await;
    let id = api
        .share_markdown(&token, "Ferry timetable", LONG_FIRST, &["bob@example.com"])
        .await;
    for _ in 2..15 {
        api.publish("alice", &id, LONG_FIRST).await;
    }
    api.publish("alice", &id, LONG_LAST).await;
    id
}

async fn get(api: &Api, cookie: &str, path: &str) -> Reply {
    api.hosted.get(path).cookie(cookie).send().await
}

#[tokio::test]
async fn an_older_version_shows_the_banner_and_a_picker_of_every_version_and_the_latest_shows_neither_banner_nor_plain_text()
 {
    let (api, bob, id) = four_versions().await;
    let older = get(&api, &bob, &format!("/s/{id}?version=2")).await;
    assert_eq!(older.status, 200, "{}", older.body);
    assert!(
        older
            .body
            .contains("You are reading version 2. The latest is version 4."),
        "{}",
        older.body
    );
    assert!(
        older.body.contains(&format!(
            "<a href=\"/s/{id}/compare?from=2&amp;to=4\">Compare with the latest</a>"
        )),
        "{}",
        older.body
    );
    assert!(
        older
            .body
            .contains("<details class=\"picker\"><summary>version 2</summary>"),
        "{}",
        older.body
    );
    assert_eq!(older.body.matches("<li><a href=\"/s/").count(), 4);
    let latest = get(&api, &bob, &format!("/s/{id}")).await;
    assert!(!latest.body.contains("You are reading"), "{}", latest.body);
    assert!(
        latest
            .body
            .contains("<details class=\"picker\"><summary>version 4</summary>"),
        "{}",
        latest.body
    );
}

#[tokio::test]
async fn a_reader_compares_two_versions_and_sees_removed_and_added_words_with_their_counts() {
    let (api, bob, id) = four_versions().await;
    let page = get(&api, &bob, &format!("/s/{id}/compare?from=2&to=4")).await;
    assert_eq!(page.status, 200, "{}", page.body);
    assert_eq!(
        page.header("content-type"),
        Some("text/html; charset=utf-8")
    );
    let body = &page.body;
    assert!(
        body.contains(&format!(
            "<div class=\"page-head\"><a href=\"/s/{id}\">{TITLE}</a><h1>Changes from version 2 to version 4</h1></div>"
        )),
        "{body}"
    );
    assert!(
        body.contains(&format!(
            "<form class=\"cmp-form\" action=\"/s/{id}/compare\" method=\"get\">"
        )),
        "{body}"
    );
    assert!(
        body.contains("<option value=\"2\" selected>2</option>"),
        "{body}"
    );
    assert!(
        body.contains("<option value=\"4\" selected>4</option>"),
        "{body}"
    );
    assert!(
        body.contains("<p class=\"counts\"><span class=\"add\">6 words added</span><span class=\"rem\">2 words removed</span></p>"),
        "{body}"
    );
    assert!(body.contains("<del>keeps</del> <ins>drops</ins>"), "{body}");
    assert!(body.contains("<del>512</del> <ins>1024</ins>"), "{body}");
    assert!(
        body.contains("aria-label=\"Markdown source of version 4, with changes marked\""),
        "{body}"
    );
    // The page loads the header menus' script and no other; a build with
    // no bundle loads none, and the policy allows scripts only with it.
    let menus = body.contains("<script type=\"module\" src=\"/flare/assets/menus-");
    assert_eq!(
        body.matches("<script").count(),
        usize::from(menus),
        "{body}"
    );
    let policy = page.header("content-security-policy").unwrap_or_default();
    assert_eq!(policy.contains("script-src 'self'"), menus, "{policy}");
}

#[tokio::test]
async fn a_reversed_pair_shows_the_same_page_from_the_older_version_to_the_newer() {
    let (api, bob, id) = four_versions().await;
    let forward = get(&api, &bob, &format!("/s/{id}/compare?from=2&to=4")).await;
    let reversed = get(&api, &bob, &format!("/s/{id}/compare?from=4&to=2")).await;
    assert_eq!(reversed.status, 200, "{}", reversed.body);
    assert_eq!(reversed.body, forward.body);
}

#[tokio::test]
async fn the_same_version_twice_runs_no_comparison_and_offers_the_picker() {
    let (api, bob, id) = four_versions().await;
    let page = get(&api, &bob, &format!("/s/{id}/compare?from=3&to=3")).await;
    assert_eq!(page.status, 200, "{}", page.body);
    let body = &page.body;
    assert!(body.contains("<h1>Compare versions</h1>"), "{body}");
    assert!(
        body.contains(
            "<p>Version 3 and version 3 are the same version. Pick two different versions to compare.</p>"
        ),
        "{body}"
    );
    assert!(body.contains("class=\"cmp-form\""), "{body}");
    assert!(!body.contains("class=\"counts\""), "{body}");
    assert!(!body.contains("<del>"), "{body}");
    let other = get(&api, &bob, &format!("/s/{id}/compare?from=3&to=4")).await;
    assert!(other.body.contains("class=\"counts\""), "{}", other.body);
}

#[tokio::test]
async fn a_refused_reader_a_missing_share_and_a_bad_query_get_the_reading_pages_not_found_page() {
    let (api, bob, id) = four_versions().await;
    assert_eq!(
        get(&api, &bob, &format!("/s/{id}/compare?from=1&to=4"))
            .await
            .status,
        200
    );
    let carol = api.session("carol").await;
    let not_found = get(&api, &carol, &format!("/s/{id}")).await;
    assert_eq!(not_found.status, 404, "{}", not_found.body);
    let refused = get(&api, &carol, &format!("/s/{id}/compare?from=1&to=4")).await;
    let missing = get(
        &api,
        &bob,
        "/s/00000000000000000000000000000000/compare?from=1&to=2",
    )
    .await;
    let mut others = vec![refused, missing];
    for query in [
        "from=0&to=4",
        "from=1&to=5",
        "from=5&to=5",
        "from=1",
        "to=4",
        "",
        "from=one&to=4",
        "from=1&to=4&from=2",
        "from=1&to=4&version=2",
    ] {
        others.push(get(&api, &bob, &format!("/s/{id}/compare?{query}")).await);
    }
    for other in &others {
        assert_eq!(other.status, 404, "{}", other.body);
        assert_eq!(other.body, not_found.body);
    }
}

#[tokio::test]
async fn an_unavailable_store_gives_a_503_page_that_retries_the_comparison() {
    let (api, bob, id) = four_versions().await;
    api.faults.shares.store(true, Ordering::SeqCst);
    let reply = get(&api, &bob, &format!("/s/{id}/compare?from=2&to=4")).await;
    assert_eq!(reply.status, 503, "{}", reply.body);
    assert!(reply.body.contains("shares::unavailable"), "{}", reply.body);
    assert!(
        reply.body.contains(&format!(
            "<a href=\"/s/{id}/compare?from=2&amp;to=4\">Retry</a>"
        )),
        "{}",
        reply.body
    );
    api.faults.shares.store(false, Ordering::SeqCst);
    let again = get(&api, &bob, &format!("/s/{id}/compare?from=2&to=4")).await;
    assert_eq!(again.status, 200, "{}", again.body);
}

#[tokio::test]
async fn comparing_versions_writes_nothing_and_leaves_the_latest_version_as_it_was() {
    let (api, bob, id) = four_versions().await;
    let before = get(&api, &bob, &format!("/s/{id}")).await;
    for query in ["from=1&to=4", "from=4&to=1", "from=2&to=2"] {
        assert_eq!(
            get(&api, &bob, &format!("/s/{id}/compare?{query}"))
                .await
                .status,
            200
        );
    }
    let after = get(&api, &bob, &format!("/s/{id}")).await;
    assert_eq!(after.body, before.body);
}

#[tokio::test]
async fn a_browser_with_no_session_is_asked_to_sign_in_before_a_comparison() {
    let (api, bob, id) = four_versions().await;
    let path = format!("/s/{id}/compare?from=1&to=2");
    let reply = api.hosted.get(&path).send().await;
    assert_eq!(reply.status, 401, "{}", reply.body);
    assert!(!reply.body.contains("Release"), "{}", reply.body);
    assert_eq!(get(&api, &bob, &path).await.status, 200);
}

/// The versions journey of `ui/flare/tests/acceptance/versions.spec.ts`,
/// run in Chromium and WebKit against this server and its memory stores,
/// which the browser reaches through a TLS front, in the journey's light,
/// dark and phone projects. alice shared four versions with bob, and bob's
/// session cookie stands for his sign-in in the browser.
/// `FLARE_VERSIONS_JOURNEY` names the `ui/flare` directory; with it unset
/// the test only checks that version 1 carries the banner.
#[tokio::test(flavor = "multi_thread")]
async fn a_reader_picks_an_older_version_sees_the_banner_and_compares_it_with_the_latest_in_a_browser()
 {
    let (api, bob, id) = four_versions_on(Api::start_behind_tls().await).await;
    let long = fifteen_versions(&api).await;
    let page = get(&api, &bob, &format!("/s/{id}?version=1")).await;
    assert!(page.body.contains("class=\"older\""), "{}", page.body);
    let folded = get(&api, &bob, &format!("/s/{long}/compare?from=1&to=15")).await;
    assert_eq!(folded.status, 200, "{}", folded.body);
    assert_eq!(folded.body.matches("<details class=\"fold\">").count(), 1);
    #[expect(
        clippy::disallowed_methods,
        reason = "CI names the ui/flare directory for the journey this test starts"
    )]
    let Some(ui) = std::env::var_os("FLARE_VERSIONS_JOURNEY") else {
        return;
    };
    let origin = api.hosted.origin.clone();
    let status = tokio::task::block_in_place(|| {
        #[expect(
            clippy::disallowed_methods,
            reason = "the test runs Playwright, which drives a browser against this server, and waits for it to exit"
        )]
        std::process::Command::new("pnpm")
            .args([
                "exec",
                "playwright",
                "test",
                "tests/acceptance/versions.spec.ts",
            ])
            .current_dir(ui)
            .env("FLARE_JOURNEY_ORIGIN", &origin)
            .env("FLARE_JOURNEY_COOKIE", &bob)
            .env("FLARE_JOURNEY_FLARE", &id)
            .env("FLARE_JOURNEY_LONG", &long)
            .status()
    })
    .unwrap();
    assert!(status.success(), "the versions journey failed: {status}");
}
