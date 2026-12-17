//! The routes the sharing dialog calls: `GET /api/recipients` and
//! `DELETE /api/recipients/<person>`, which read and forget the caller's
//! own past recipients, and the grant and team routes, which now take the
//! page's cookie under the comment routes' headers. The grant list tells
//! the share's owner, and no one else, whether everyone signed in can be
//! chosen. Each refusal test also shows the admitted case.

use crate::api::{Api, parse};
use serde_json::{Value, json};
use std::sync::atomic::Ordering;

fn code(body: &Value) -> &str {
    body["code"].as_str().unwrap_or_default()
}

/// The people in `list`, in order.
fn people(list: &Value) -> Vec<&str> {
    list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["person"].as_str().unwrap())
        .collect()
}

async fn recipients(api: &Api, cookie: &str, query: &str) -> (u16, Value) {
    let reply = api
        .browser("GET", &format!("/api/recipients{query}"), cookie)
        .send()
        .await;
    (reply.status, parse(&reply))
}

#[tokio::test]
async fn the_recipients_route_lists_the_callers_own_people_matching_the_text_most_recent_first() {
    let api = Api::start().await;
    let alice = api.token_for("alice").await;
    api.share(&alice, "One", &["ana@example.com"], &[]).await;
    api.share(
        &alice,
        "Two",
        &["daniel@example.com", "ola@example.com"],
        &[],
    )
    .await;
    api.share(&alice, "Three", &["ana@example.com"], &[]).await;
    let session = api.session("alice").await;
    let (status, list) = recipients(&api, &session, "?q=AN").await;
    assert_eq!(status, 200, "{list}");
    assert_eq!(people(&list), ["ana@example.com", "daniel@example.com"]);
    assert_eq!(list["items"][0]["shares"], 2);
    assert!(
        list["items"][0]["last_shared"]
            .as_str()
            .unwrap()
            .ends_with('Z')
    );
    let (_, limited) = recipients(&api, &session, "?limit=1").await;
    assert_eq!(people(&limited), ["ana@example.com"]);
    let carol = api.session("carol").await;
    let (_, theirs) = recipients(&api, &carol, "").await;
    assert!(people(&theirs).is_empty(), "{theirs}");
}

#[tokio::test]
async fn a_query_over_254_bytes_or_a_limit_outside_1_to_20_is_refused_and_one_inside_is_answered() {
    let api = Api::start().await;
    let session = api.session("alice").await;
    let long = "a".repeat(255);
    for query in [
        format!("?q={long}"),
        "?limit=0".to_owned(),
        "?limit=21".to_owned(),
    ] {
        let (status, refused) = recipients(&api, &session, &query).await;
        assert_eq!(
            (status, code(&refused)),
            (400, "flare::requests::bad_query"),
            "{query}"
        );
    }
    let longest = "a".repeat(254);
    for query in [format!("?q={longest}"), "?limit=20".to_owned()] {
        let (status, list) = recipients(&api, &session, &query).await;
        assert_eq!(status, 200, "{query}: {list}");
    }
}

#[tokio::test]
async fn forget_removes_one_suggestion_and_keeps_the_grant() {
    let api = Api::start().await;
    let alice = api.token_for("alice").await;
    let flare = api.share(&alice, "One", &["bob@example.com"], &[]).await;
    let session = api.session("alice").await;
    let forget = |cookie: String| {
        let api = &api;
        async move {
            let reply = api
                .browser("DELETE", "/api/recipients/bob%40example.com", &cookie)
                .body("application/json", Vec::new())
                .send()
                .await;
            (reply.status, parse(&reply))
        }
    };
    let (status, first) = forget(session.clone()).await;
    assert_eq!(status, 200, "{first}");
    assert_eq!(
        first,
        json!({"person": "bob@example.com", "forgotten": true})
    );
    let (_, second) = forget(session.clone()).await;
    assert_eq!(second["forgotten"], false);
    let (_, list) = recipients(&api, &session, "").await;
    assert!(people(&list).is_empty(), "{list}");
    let bob = api.token_for("bob").await;
    let (opened, _) = api
        .read("GET", &format!("/api/shares/{flare}"), Some(&bob))
        .await;
    assert_eq!(opened, 200);
}

#[tokio::test]
async fn forget_refuses_a_name_that_is_not_an_address_and_takes_one_that_is() {
    let api = Api::start().await;
    let session = api.session("alice").await;
    let reply = api
        .browser("DELETE", "/api/recipients/bob", &session)
        .body("application/json", Vec::new())
        .send()
        .await;
    assert_eq!(
        (reply.status, code(&parse(&reply))),
        (400, "flare::recipients::not_an_address")
    );
    let reply = api
        .browser("DELETE", "/api/recipients/bob@example.com", &session)
        .body("application/json", Vec::new())
        .send()
        .await;
    assert_eq!(reply.status, 200, "{}", reply.body);
}

#[tokio::test]
async fn a_list_of_past_recipients_that_does_not_answer_gives_503_and_a_share_still_succeeds() {
    let api = Api::start().await;
    let alice = api.token_for("alice").await;
    let session = api.session("alice").await;
    api.faults.past_recipients.store(true, Ordering::SeqCst);
    api.share(&alice, "One", &["bob@example.com"], &[]).await;
    let (status, refused) = recipients(&api, &session, "").await;
    assert_eq!(
        (status, code(&refused)),
        (503, "flare::suggestions::unavailable")
    );
    api.faults.past_recipients.store(false, Ordering::SeqCst);
    let (status, list) = recipients(&api, &session, "").await;
    assert_eq!(status, 200, "{list}");
}

#[tokio::test]
async fn the_dialogs_routes_take_the_session_cookie_only_with_the_headers_a_page_of_this_site_sends()
 {
    let api = Api::start().await;
    let alice = api.token_for("alice").await;
    let flare = api.share(&alice, "One", &["bob@example.com"], &[]).await;
    let session = api.session("alice").await;
    let grant = json!({"with": ["carol@example.com"]}).to_string();
    let revoke = json!({"with": ["carol@example.com"]}).to_string();
    let empty = String::new();
    let routes = [
        ("GET", "/api/recipients".to_owned(), None),
        (
            "DELETE",
            "/api/recipients/dan@example.com".to_owned(),
            Some(&empty),
        ),
        ("GET", format!("/api/grants/{flare}"), None),
        ("POST", format!("/api/grants/{flare}"), Some(&grant)),
        ("DELETE", format!("/api/grants/{flare}"), Some(&revoke)),
        ("GET", "/api/teams".to_owned(), None),
    ];
    for (method, path, body) in &routes {
        for site in [None, Some("cross-site")] {
            let mut call = api.hosted.request(method, path).cookie(&session);
            if let Some(body) = body {
                call = call.body("application/json", body.as_bytes().to_vec());
            }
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
        let mut call = api.browser(method, path, &session);
        if let Some(body) = body {
            call = call.body("application/json", body.as_bytes().to_vec());
        }
        let reply = call.send().await;
        assert_eq!(reply.status, 200, "{method} {path}: {}", reply.body);
        let mut call = api.call(method, path, Some(&alice));
        if let Some(body) = body {
            call = call.body("application/json", body.as_bytes().to_vec());
        }
        let reply = call.send().await;
        assert_eq!(reply.status, 200, "token {method} {path}: {}", reply.body);
    }
}

#[tokio::test]
async fn the_owners_grant_list_offers_everyone_at_the_admit_domain() {
    let api = Api::start_with_domain().await;
    let alice = api.token_for("alice").await;
    let flare = api.share(&alice, "One", &["bob@example.com"], &[]).await;
    let (status, list) = api
        .read("GET", &format!("/api/grants/{flare}"), Some(&alice))
        .await;
    assert_eq!(status, 200, "{list}");
    assert_eq!(
        list["everyone"],
        json!({"available": true, "audience": "example.com", "refusal": null})
    );
}

#[tokio::test]
async fn under_an_admit_rule_that_admits_anyone_the_owner_learns_everyone_is_not_available() {
    let api = Api::start().await;
    let alice = api.token_for("alice").await;
    let flare = api.share(&alice, "One", &[], &[]).await;
    let (_, list) = api
        .read("GET", &format!("/api/grants/{flare}"), Some(&alice))
        .await;
    assert_eq!(
        list["everyone"],
        json!({
            "available": false,
            "audience": null,
            "refusal": "flare::grants::everyone_unbounded"
        })
    );
    let open = Api::start_everyone_signed_in().await;
    let alice = open.token_for("alice").await;
    let flare = open.share(&alice, "One", &[], &[]).await;
    let (_, list) = open
        .read("GET", &format!("/api/grants/{flare}"), Some(&alice))
        .await;
    assert_eq!(list["everyone"]["available"], true);
    assert_eq!(list["everyone"]["audience"], "signed-in");
}

/// The sharing journey: the owner shares from the dialog in a real browser,
/// which reaches this server through a TLS front. For each Playwright
/// project (light, dark and phone in Chromium and in WebKit) alice shares
/// one flare with nobody, and her team `design` holds her and bob, so the
/// projects never read each other's grants. `FLARE_SHARING_JOURNEY` names
/// the `ui/flare` directory, and `FLARE_JOURNEY_SHOTS`, when set, the
/// directory for the light project's screenshots; with the first unset the
/// test only checks that the owner's reading page holds the Share
/// placeholder.
#[tokio::test(flavor = "multi_thread")]
async fn an_owner_shares_from_the_dialog_and_removes_a_grant_in_a_browser() {
    let api = Api::start_with_domain_behind_tls().await;
    let token = api.token_for("alice").await;
    let (status, _) = api
        .json(
            "POST",
            "/api/teams",
            Some(&token),
            json!({"name": "design"}),
        )
        .await;
    assert_eq!(status, 201);
    let (status, _) = api
        .json(
            "POST",
            "/api/teams/design/members",
            Some(&token),
            json!({"with": ["bob@example.com"]}),
        )
        .await;
    assert_eq!(status, 200);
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
            .share(&token, &format!("Release notes ({project})"), &[], &[])
            .await;
        shares.push(format!("{project}:{flare}"));
    }
    let alice = api.session("alice").await;
    let first = shares[0].split(':').nth(1).unwrap().to_owned();
    let page = api
        .hosted
        .get(&format!("/s/{first}"))
        .cookie(&alice)
        .send()
        .await;
    assert!(page.body.contains("data-share-flare"), "{}", page.body);
    #[expect(
        clippy::disallowed_methods,
        reason = "CI names the ui/flare directory for the journey this test starts"
    )]
    let Some(ui) = std::env::var_os("FLARE_SHARING_JOURNEY") else {
        return;
    };
    #[expect(
        clippy::disallowed_methods,
        reason = "a local run names the directory for the journey's screenshots"
    )]
    let shots = std::env::var_os("FLARE_JOURNEY_SHOTS").unwrap_or_default();
    let origin = api.hosted.origin.clone();
    let status = tokio::task::block_in_place(|| {
        #[expect(
            clippy::disallowed_methods,
            reason = "the test runs Playwright, which drives a browser against this server, and waits for it to exit"
        )]
        std::process::Command::new("pnpm")
            .args(["exec", "playwright", "test", "tests/acceptance/sharing.spec.ts"])
            .current_dir(ui)
            .env("FLARE_JOURNEY_ORIGIN", &origin)
            .env("FLARE_JOURNEY_COOKIE", &alice)
            .env("FLARE_JOURNEY_SHARES", shares.join(","))
            .env("FLARE_JOURNEY_SHOTS", shots)
            .status()
    })
    .unwrap();
    assert!(status.success(), "the sharing journey failed: {status}");
}
