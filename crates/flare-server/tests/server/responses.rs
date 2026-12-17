//! `GET /api/shares/<id>/responses` on the hosted site: the shares that
//! respond to a flare, newest first, listed only to a caller who can open
//! both, with the page's cookie under the same headers as the comment
//! routes. Each refusal test also shows the admitted case.

use crate::api::Api;
use serde_json::{Value, json};
use std::sync::atomic::Ordering;

fn code(body: &Value) -> &str {
    body["code"].as_str().unwrap_or_default()
}

fn shares(list: &Value) -> Vec<&str> {
    list["responses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["id"].as_str().unwrap())
        .collect()
}

/// Alice's flare, shared with bob and carol, with each one's token.
async fn three(api: &Api) -> (String, String, String, String) {
    let alice = api.token_for("alice").await;
    let bob = api.token_for("bob").await;
    let carol = api.token_for("carol").await;
    let flare = api
        .share(
            &alice,
            "Plan",
            &["bob@example.com", "carol@example.com"],
            &[],
        )
        .await;
    (alice, bob, carol, flare)
}

async fn responses(api: &Api, token: &str, path: &str) -> (u16, Value) {
    api.read("GET", path, Some(token)).await
}

#[tokio::test]
async fn a_reader_lists_the_responses_newest_first_with_their_version_owner_others_and_comments() {
    let api = Api::start().await;
    let (alice, bob, carol, flare) = three(&api).await;
    let other = api
        .share(
            &alice,
            "Timetable",
            &["bob@example.com", "carol@example.com"],
            &[],
        )
        .await;
    let older = api
        .share(&bob, "Review", &["carol@example.com"], &[&flare])
        .await;
    let newer = api
        .share(&bob, "Counter", &["carol@example.com"], &[&flare, &other])
        .await;
    for key in ["one", "two"] {
        let (status, _) = api
            .json(
                "POST",
                "/api/comments",
                Some(&carol),
                json!({"flare": newer, "body": "a comment", "key": key}),
            )
            .await;
        assert_eq!(status, 201);
    }
    let (status, list) = responses(&api, &carol, &format!("/api/shares/{flare}/responses")).await;
    assert_eq!(status, 200, "{list}");
    assert_eq!(list["flare"], flare.as_str());
    assert_eq!(shares(&list), vec![newer.as_str(), older.as_str()]);
    let first = &list["responses"][0];
    assert_eq!(first["title"], "Counter");
    assert_eq!(first["format"], "markdown");
    assert_eq!(first["owner"], "bob@example.com");
    assert_eq!(first["version"], 1);
    assert!(first["at"].as_str().unwrap().ends_with('Z'));
    assert_eq!(first["also"], json!([{"id": other, "title": "Timetable"}]));
    assert_eq!(first["comments"], 2);
    assert_eq!(list["responses"][1]["comments"], 0);
    assert!(list.get("before").is_none(), "{list}");
}

#[tokio::test]
async fn a_response_the_reader_cannot_open_has_no_row_and_the_flares_owner_sees_it() {
    let api = Api::start().await;
    let (alice, bob, carol, flare) = three(&api).await;
    api.share(&bob, "Private", &[], &[&flare]).await;
    let path = format!("/api/shares/{flare}/responses");
    let (status, hidden) = responses(&api, &carol, &path).await;
    assert_eq!(status, 200, "{hidden}");
    assert_eq!(hidden["responses"], json!([]));
    assert!(hidden.get("before").is_none());
    let (_, shown) = responses(&api, &alice, &path).await;
    assert_eq!(shown["responses"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_flare_the_caller_cannot_open_answers_as_a_missing_flare_does() {
    let api = Api::start().await;
    let (_alice, bob, _carol, flare) = three(&api).await;
    let stranger = api.token_for("dan").await;
    let (refused_status, refused) =
        responses(&api, &stranger, &format!("/api/shares/{flare}/responses")).await;
    let missing_id = "0".repeat(32);
    let (missing_status, missing) = responses(
        &api,
        &stranger,
        &format!("/api/shares/{missing_id}/responses"),
    )
    .await;
    assert_eq!(
        (refused_status, code(&refused)),
        (404, "flare::shares::not_found")
    );
    assert_eq!((missing_status, &missing), (refused_status, &refused));
    let (status, _) = responses(&api, &bob, &format!("/api/shares/{flare}/responses")).await;
    assert_eq!(status, 200);
}

#[tokio::test]
async fn a_page_cut_by_its_limit_names_the_cursor_of_the_next_and_the_last_names_none() {
    let api = Api::start().await;
    let (_alice, bob, carol, flare) = three(&api).await;
    let mut made = Vec::new();
    for title in ["One", "Two", "Three"] {
        made.push(
            api.share(&bob, title, &["carol@example.com"], &[&flare])
                .await,
        );
    }
    let (_, first) = responses(
        &api,
        &carol,
        &format!("/api/shares/{flare}/responses?limit=2"),
    )
    .await;
    assert_eq!(shares(&first), vec![made[2].as_str(), made[1].as_str()]);
    let before = first["before"].as_str().unwrap();
    let (status, rest) = responses(
        &api,
        &carol,
        &format!("/api/shares/{flare}/responses?limit=2&before={before}"),
    )
    .await;
    assert_eq!(status, 200, "{rest}");
    assert_eq!(shares(&rest), vec![made[0].as_str()]);
    assert!(rest.get("before").is_none());
}

#[tokio::test]
async fn a_cursor_of_another_flare_or_a_malformed_one_is_refused_and_its_own_is_admitted() {
    let api = Api::start().await;
    let (alice, bob, carol, flare) = three(&api).await;
    let other = api
        .share(
            &alice,
            "Other",
            &["bob@example.com", "carol@example.com"],
            &[],
        )
        .await;
    for _ in 0..2 {
        api.share(&bob, "Reply", &["carol@example.com"], &[&other])
            .await;
        api.share(&bob, "Reply", &["carol@example.com"], &[&flare])
            .await;
    }
    let (_, of_other) = responses(
        &api,
        &carol,
        &format!("/api/shares/{other}/responses?limit=1"),
    )
    .await;
    let foreign = of_other["before"].as_str().unwrap();
    let activity = "fc1.AAAAAAAAAC8";
    for cursor in [foreign, "x", activity] {
        let (status, refused) = responses(
            &api,
            &carol,
            &format!("/api/shares/{flare}/responses?before={cursor}"),
        )
        .await;
        assert_eq!(
            (status, code(&refused)),
            (400, "flare::responses::bad_cursor"),
            "{cursor}"
        );
    }
    let (_, own) = responses(
        &api,
        &carol,
        &format!("/api/shares/{flare}/responses?limit=1"),
    )
    .await;
    let before = own["before"].as_str().unwrap();
    let (status, _) = responses(
        &api,
        &carol,
        &format!("/api/shares/{flare}/responses?before={before}"),
    )
    .await;
    assert_eq!(status, 200);
}

#[tokio::test]
async fn a_page_takes_the_session_cookie_only_with_the_headers_a_page_of_this_site_sends() {
    let api = Api::start().await;
    let (_alice, _bob, _carol, flare) = three(&api).await;
    let cookie = api.session("carol").await;
    let path = format!("/api/shares/{flare}/responses");
    for site in [None, Some("cross-site")] {
        let mut call = api.hosted.request("GET", &path).cookie(&cookie);
        if let Some(site) = site {
            call = call.header("Sec-Fetch-Site", site);
        }
        let reply = call.send().await;
        assert_eq!(
            (reply.status, reply.code()),
            (403, Some("flare::requests::wrong_origin".to_owned())),
            "{site:?}"
        );
    }
    let reply = api.browser("GET", &path, &cookie).send().await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert!(reply.body.contains("\"responses\""));
}

#[tokio::test]
async fn a_response_store_that_does_not_answer_gives_503_and_never_a_partial_page() {
    let api = Api::start().await;
    let (_alice, bob, carol, flare) = three(&api).await;
    api.share(&bob, "Review", &["carol@example.com"], &[&flare])
        .await;
    let path = format!("/api/shares/{flare}/responses");
    api.faults.responses.store(true, Ordering::SeqCst);
    let (status, failed) = responses(&api, &carol, &path).await;
    api.faults.responses.store(false, Ordering::SeqCst);
    assert_eq!(status, 503, "{failed}");
    assert!(failed.get("responses").is_none());
    let (status, list) = responses(&api, &carol, &path).await;
    assert_eq!((status, shares(&list).len()), (200, 1));
}

/// The responses journey of `ui/flare/tests/acceptance/responses.spec.ts`,
/// run in Chromium and WebKit against this server and its memory stores,
/// which the browser reaches through a TLS front. alice shares a page with
/// bob and carol, bob responds to it twice, sharing each response with
/// carol, and carol's session cookie stands for her sign-in in the browser.
/// `FLARE_RESPONSES_JOURNEY` names the `ui/flare` directory; with it unset
/// the test only checks that the page holds the section the journey drives.
#[tokio::test(flavor = "multi_thread")]
async fn a_reader_sees_two_responses_newest_first_in_a_browser() {
    let api = Api::start_behind_tls().await;
    let (_alice, bob, _carol, flare) = three(&api).await;
    let titles = [
        "Review: weather holds, with the deck plans",
        "Counter-proposal: hold by wave height as well as gust",
    ];
    for title in titles {
        api.share(&bob, title, &["carol@example.com"], &[&flare])
            .await;
    }
    let cookie = api.session("carol").await;
    let page = api
        .hosted
        .get(&format!("/s/{flare}"))
        .cookie(&cookie)
        .send()
        .await;
    assert!(
        page.body.contains("<section id=\"responses\""),
        "{}",
        page.body
    );
    #[expect(
        clippy::disallowed_methods,
        reason = "CI names the ui/flare directory for the journey this test starts"
    )]
    let Some(ui) = std::env::var_os("FLARE_RESPONSES_JOURNEY") else {
        return;
    };
    let origin = api.hosted.origin.clone();
    let status = tokio::task::block_in_place(|| {
        #[expect(
            clippy::disallowed_methods,
            reason = "the test runs Playwright, which drives a browser against this server, and waits for it to exit"
        )]
        std::process::Command::new("pnpm")
            .args(["exec", "playwright", "test", "tests/acceptance/responses.spec.ts"])
            .current_dir(ui)
            .env("FLARE_JOURNEY_ORIGIN", &origin)
            .env("FLARE_JOURNEY_COOKIE", &cookie)
            .env("FLARE_JOURNEY_SHARE", &flare)
            .env("FLARE_JOURNEY_RESPONSES", titles.join("\n"))
            .status()
    })
    .unwrap();
    assert!(status.success(), "the responses journey failed: {status}");
}

/// The share and response store calls that a reading page of `flare`
/// costs carol.
async fn render_calls(api: &Api, cookie: &str, flare: &str) -> usize {
    let before = api.faults.calls.load(Ordering::SeqCst);
    let page = api
        .hosted
        .get(&format!("/s/{flare}"))
        .cookie(cookie)
        .send()
        .await;
    assert_eq!(page.status, 200, "{}", page.body);
    api.faults.calls.load(Ordering::SeqCst) - before
}

#[tokio::test]
async fn the_reading_page_counts_its_responses_with_one_share_read_for_each() {
    let api = Api::start().await;
    let (alice, bob, _carol, flare) = three(&api).await;
    let other = api
        .share(
            &alice,
            "Other",
            &["bob@example.com", "carol@example.com"],
            &[],
        )
        .await;
    let quiet = api
        .share(
            &alice,
            "Quiet",
            &["bob@example.com", "carol@example.com"],
            &[],
        )
        .await;
    for _ in 0..50 {
        api.share(&bob, "Reply", &["carol@example.com"], &[&flare, &other])
            .await;
    }
    let cookie = api.session("carol").await;
    let none = render_calls(&api, &cookie, &quiet).await;
    let fifty = render_calls(&api, &cookie, &flare).await;
    let extra = fifty - none;
    println!("a page with 50 responses costs {extra} more store calls than one with none");
    assert!(extra <= 52, "{extra} store calls for 50 responses");
}
