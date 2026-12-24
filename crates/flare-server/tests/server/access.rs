//! The no-access page and `POST /s/<id>/access` on the hosted site, the
//! owner's "Asked for access" line and `GET /api/access-requests`. Each
//! refusal test also shows the admitted case.

use crate::api::Api;
use crate::harness::Reply;
use std::sync::atomic::Ordering;
use std::time::Duration;

const TITLE: &str = "Quarterly plan";

/// A server whose alice shares a flare with bob, and alice's token.
async fn shared(api: &Api) -> (String, String) {
    let alice = api.token_for("alice").await;
    let id = api
        .share_markdown(&alice, TITLE, "# Plan\n\nText.\n", &["bob@example.com"])
        .await;
    (alice, id)
}

async fn read(api: &Api, cookie: &str, path: &str) -> Reply {
    api.hosted.get(path).cookie(cookie).send().await
}

/// The no-access page's button, posted as a browser posts a same-origin
/// form.
async fn ask(api: &Api, cookie: &str, id: &str) -> Reply {
    api.hosted
        .request("POST", &format!("/s/{id}/access"))
        .cookie(cookie)
        .browser_post_under(None)
        .form(&[])
        .send()
        .await
}

/// The requests alice's `flare requests` lists.
async fn requests(api: &Api, token: &str) -> serde_json::Value {
    let (status, list) = api.read("GET", "/api/access-requests", Some(token)).await;
    assert_eq!(status, 200, "{list}");
    list
}

#[tokio::test]
async fn by_default_a_person_without_access_gets_the_missing_flares_page_and_the_ask_is_not_found()
{
    let api = Api::start().await;
    let (alice, id) = shared(&api).await;
    let carol = api.session("carol").await;
    let refused = read(&api, &carol, &format!("/s/{id}")).await;
    let missing = read(&api, &carol, "/s/00000000000000000000000000000000").await;
    assert_eq!(refused.status, 404);
    assert_eq!(refused.body, missing.body);
    assert!(!refused.body.contains("Ask the owner"), "{}", refused.body);
    let asked = ask(&api, &carol, &id).await;
    assert_eq!(asked.status, 404, "{}", asked.body);
    assert!(asked.body.contains("shares::not_found"), "{}", asked.body);
    assert_eq!(requests(&api, &alice).await["items"], serde_json::json!([]));
    // The admitted twin: bob, who holds a grant, reads the flare.
    let bob = api.session("bob").await;
    assert_eq!(read(&api, &bob, &format!("/s/{id}")).await.status, 200);
}

#[tokio::test]
async fn with_ask_owner_a_person_without_access_sees_the_no_access_page_with_no_title_or_owner() {
    let api = Api::start_asking_owner().await;
    let (_, id) = shared(&api).await;
    let carol = api.session("carol").await;
    let page = read(&api, &carol, &format!("/s/{id}")).await;
    assert_eq!(page.status, 403, "{}", page.body);
    assert!(page.body.contains("<h1>You cannot open this flare</h1>"));
    assert!(page.body.contains("Ask the owner for access</button>"));
    assert!(page.body.contains(&format!("action=\"/s/{id}/access\"")));
    assert!(!page.body.contains(TITLE));
    assert!(!page.body.contains("alice"));
    // The page loads the header menus' script and no other; a build with
    // no bundle loads none, and the policy allows scripts only with it.
    let menus = page
        .body
        .contains("<script type=\"module\" src=\"/flare/assets/menus-");
    assert_eq!(
        page.body.matches("<script").count(),
        usize::from(menus),
        "{}",
        page.body
    );
    let policy = page.header("content-security-policy").unwrap_or_default();
    assert_eq!(policy.contains("script-src 'self'"), menus, "{policy}");
    // A reader still reads the flare.
    let bob = api.session("bob").await;
    assert_eq!(read(&api, &bob, &format!("/s/{id}")).await.status, 200);
}

#[tokio::test]
async fn with_ask_owner_a_missing_flare_and_a_malformed_id_still_get_not_found() {
    let api = Api::start_asking_owner().await;
    let (_, id) = shared(&api).await;
    let carol = api.session("carol").await;
    let missing = read(&api, &carol, "/s/00000000000000000000000000000000").await;
    let malformed = read(&api, &carol, "/s/not..an-id").await;
    for page in [&missing, &malformed] {
        assert_eq!(page.status, 404, "{}", page.body);
        assert!(page.body.contains("shares::not_found"), "{}", page.body);
    }
    assert_eq!(read(&api, &carol, &format!("/s/{id}")).await.status, 403);
}

#[tokio::test]
async fn pressing_the_button_stores_one_request_and_the_page_then_shows_its_date() {
    let api = Api::start_asking_owner().await;
    let (alice, id) = shared(&api).await;
    let carol = api.session("carol").await;
    let first = ask(&api, &carol, &id).await;
    assert_eq!(first.status, 303, "{}", first.body);
    assert_eq!(first.header("location"), Some(format!("/s/{id}").as_str()));
    let page = read(&api, &carol, &format!("/s/{id}")).await;
    assert_eq!(page.status, 403);
    assert!(
        page.body.contains("Your request for access was sent on"),
        "{}",
        page.body
    );
    assert!(
        !page.body.contains("Ask the owner for access"),
        "{}",
        page.body
    );
    let list = requests(&api, &alice).await;
    let asked = list["items"][0]["asked"].clone();
    api.hosted
        .time
        .advance(Duration::from_secs(3 * 24 * 60 * 60));
    let second = ask(&api, &carol, &id).await;
    assert_eq!(second.status, 303, "{}", second.body);
    let again = requests(&api, &alice).await;
    assert_eq!(again["items"].as_array().map(Vec::len), Some(1), "{again}");
    assert_eq!(again["items"][0]["asked"], asked);
    let later = read(&api, &carol, &format!("/s/{id}")).await;
    let date = |body: &str| body.split_once("sent on").map(|(_, rest)| rest.to_owned());
    assert_eq!(date(&later.body), date(&page.body));
}

#[tokio::test]
async fn the_owner_lists_the_request_and_sees_the_asked_line() {
    let api = Api::start_asking_owner().await;
    let (alice, id) = shared(&api).await;
    let carol = api.session("carol").await;
    ask(&api, &carol, &id).await;
    let list = requests(&api, &alice).await;
    let asked = list["items"][0]["asked"].as_str().unwrap();
    assert_eq!(
        list["items"],
        serde_json::json!([{
            "requester": "carol@example.com",
            "flare": id,
            "title": TITLE,
            "asked": asked,
        }])
    );
    assert_eq!(list["more"], false);
    let owner = api.session("alice").await;
    let page = read(&api, &owner, &format!("/s/{id}")).await;
    assert!(
        page.body.contains(
            "<div class=\"asked\"><b>Asked for access</b><span>carol@example.com</span></div>"
        ),
        "{}",
        page.body
    );
}

#[tokio::test]
async fn a_reader_and_the_requester_never_see_the_request() {
    // An admin is covered by the share API's unit tests, because the
    // HTTP routes cannot grant the admin role.
    let api = Api::start_asking_owner().await;
    let (alice, id) = shared(&api).await;
    let carol = api.session("carol").await;
    ask(&api, &carol, &id).await;
    let bob = api.session("bob").await;
    let page = read(&api, &bob, &format!("/s/{id}")).await;
    assert_eq!(page.status, 200, "{}", page.body);
    assert!(!page.body.contains("Asked for access"));
    for name in ["bob", "carol"] {
        let token = api.token_for(name).await;
        assert_eq!(
            requests(&api, &token).await["items"],
            serde_json::json!([]),
            "{name}"
        );
    }
    // The admitted twin: the owner lists it.
    assert_eq!(
        requests(&api, &alice).await["items"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
}

#[tokio::test]
async fn a_request_past_thirty_days_is_not_listed_and_the_person_can_ask_again() {
    let api = Api::start_asking_owner().await;
    let (alice, id) = shared(&api).await;
    let carol = api.session("carol").await;
    ask(&api, &carol, &id).await;
    api.hosted
        .time
        .advance(Duration::from_secs(30 * 24 * 60 * 60));
    assert_eq!(requests(&api, &alice).await["items"], serde_json::json!([]));
    let carol = api.session("carol").await;
    let page = read(&api, &carol, &format!("/s/{id}")).await;
    assert!(
        page.body.contains("Ask the owner for access</button>"),
        "{}",
        page.body
    );
    assert_eq!(ask(&api, &carol, &id).await.status, 303);
    assert_eq!(
        requests(&api, &alice).await["items"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
}

#[tokio::test]
async fn a_cross_site_post_is_refused_before_any_write() {
    let api = Api::start_asking_owner().await;
    let (alice, id) = shared(&api).await;
    let carol = api.session("carol").await;
    let path = format!("/s/{id}/access");
    let cross = api
        .hosted
        .request("POST", &path)
        .cookie(&carol)
        .header("Origin", "https://attacker.example")
        .header("Sec-Fetch-Site", "cross-site")
        .header("Sec-Fetch-Mode", "navigate")
        .form(&[])
        .send()
        .await;
    let bare = api
        .hosted
        .request("POST", &path)
        .cookie(&carol)
        .form(&[])
        .send()
        .await;
    for refused in [&cross, &bare] {
        assert_eq!(refused.status, 403, "{}", refused.body);
        assert!(refused.body.contains("request::origin"), "{}", refused.body);
    }
    assert_eq!(requests(&api, &alice).await["items"], serde_json::json!([]));
    // The admitted twin: the same post from the site's own page.
    assert_eq!(ask(&api, &carol, &id).await.status, 303);
}

#[tokio::test]
async fn a_person_who_gained_access_gets_not_found_from_the_button_and_nothing_is_written() {
    let api = Api::start_asking_owner().await;
    let (alice, id) = shared(&api).await;
    let bob = api.session("bob").await;
    let asked = ask(&api, &bob, &id).await;
    assert_eq!(asked.status, 404, "{}", asked.body);
    let owner = api.session("alice").await;
    let owns = ask(&api, &owner, &id).await;
    assert_eq!(owns.status, 404, "{}", owns.body);
    assert_eq!(requests(&api, &alice).await["items"], serde_json::json!([]));
}

#[tokio::test]
async fn a_store_that_does_not_answer_gives_the_try_again_page_and_a_retry_stores_the_request() {
    let api = Api::start_asking_owner().await;
    let (alice, id) = shared(&api).await;
    let carol = api.session("carol").await;
    api.faults.access.store(true, Ordering::SeqCst);
    let failed = ask(&api, &carol, &id).await;
    assert_eq!(failed.status, 503, "{}", failed.body);
    assert!(
        failed
            .body
            .contains("Your request may not have been sent. Try again.")
    );
    assert!(failed.body.contains("Ask the owner for access</button>"));
    let page = read(&api, &carol, &format!("/s/{id}")).await;
    assert_eq!(page.status, 503, "{}", page.body);
    api.faults.access.store(false, Ordering::SeqCst);
    assert_eq!(ask(&api, &carol, &id).await.status, 303);
    assert_eq!(
        requests(&api, &alice).await["items"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
}

#[tokio::test]
async fn a_press_with_no_session_asks_for_sign_in_and_writes_nothing() {
    let api = Api::start_asking_owner().await;
    let (alice, id) = shared(&api).await;
    let anonymous = api
        .hosted
        .request("POST", &format!("/s/{id}/access"))
        .browser_post_under(None)
        .form(&[])
        .send()
        .await;
    assert_eq!(anonymous.status, 401, "{}", anonymous.body);
    assert_eq!(requests(&api, &alice).await["items"], serde_json::json!([]));
    // The admitted twin: the same press with a session.
    let carol = api.session("carol").await;
    assert_eq!(ask(&api, &carol, &id).await.status, 303);
}

/// The access request journey of
/// `ui/flare/tests/acceptance/access.spec.ts`, run in Chromium and WebKit
/// against this server and its memory stores, which the browser reaches
/// through a TLS front, in the journey's light, dark and phone projects of
/// each browser. alice owns one flare for each project, so each project
/// asks for access once; carol's and alice's session cookies stand for
/// their sign-ins in the browser. `FLARE_ACCESS_JOURNEY` names the
/// `ui/flare` directory; with it unset the test only checks that carol
/// sees the button.
#[tokio::test(flavor = "multi_thread")]
async fn a_person_without_access_asks_in_a_browser_and_the_owner_sees_who_asked() {
    let api = Api::start_asking_owner_behind_tls().await;
    let alice = api.token_for("alice").await;
    let mut flares = serde_json::Map::new();
    for project in [
        "light",
        "dark",
        "phone",
        "webkit-light",
        "webkit-dark",
        "webkit-phone",
    ] {
        let id = api
            .share_markdown(&alice, TITLE, "# Plan\n\nText.\n", &["bob@example.com"])
            .await;
        flares.insert(project.to_owned(), serde_json::Value::String(id));
    }
    let carol = api.session("carol").await;
    let owner = api.session("alice").await;
    let first = flares["light"].as_str().unwrap_or_default();
    let page = read(&api, &carol, &format!("/s/{first}")).await;
    assert!(
        page.body.contains("Ask the owner for access</button>"),
        "{}",
        page.body
    );
    #[expect(
        clippy::disallowed_methods,
        reason = "CI names the ui/flare directory for the journey this test starts"
    )]
    let Some(ui) = std::env::var_os("FLARE_ACCESS_JOURNEY") else {
        return;
    };
    let origin = api.hosted.origin.clone();
    let flares = serde_json::Value::Object(flares).to_string();
    let status = tokio::task::block_in_place(|| {
        #[expect(
            clippy::disallowed_methods,
            reason = "the test runs Playwright, which drives a browser against this server, and waits for it to exit"
        )]
        std::process::Command::new("pnpm")
            .args(["exec", "playwright", "test", "tests/acceptance/access.spec.ts"])
            .current_dir(ui)
            .env("FLARE_JOURNEY_ORIGIN", &origin)
            .env("FLARE_JOURNEY_COOKIE", &carol)
            .env("FLARE_JOURNEY_OWNER_COOKIE", &owner)
            .env("FLARE_JOURNEY_FLARES", &flares)
            .status()
    })
    .unwrap();
    assert!(
        status.success(),
        "the access request journey failed: {status}"
    );
}

#[tokio::test]
async fn a_persons_21st_ask_in_one_day_draws_the_limit_message_with_no_button_and_writes_nothing() {
    let api = Api::start_asking_owner().await;
    let alice = api.token_for("alice").await;
    let mut ids = Vec::new();
    for n in 0..21 {
        let id = api
            .share_markdown(
                &alice,
                &format!("Plan {n}"),
                "# Plan\n",
                &["bob@example.com"],
            )
            .await;
        ids.push(id);
    }
    let carol = api.session("carol").await;
    for id in &ids[..20] {
        let asked = ask(&api, &carol, id).await;
        assert_eq!(asked.status, 303, "{}", asked.body);
    }
    let last = ids.last().unwrap();
    let refused = ask(&api, &carol, last).await;
    assert_eq!(refused.status, 429, "{}", refused.body);
    assert!(
        refused.body.contains(
            "You have asked for access to 20 flares today, the most in one day. You can ask again tomorrow."
        ),
        "{}",
        refused.body
    );
    assert!(
        !refused.body.contains("Ask the owner for access"),
        "{}",
        refused.body
    );
    let listed = requests(&api, &alice).await;
    assert_eq!(listed["items"].as_array().map(Vec::len), Some(20));
    // A repeat of a live request still answers it.
    assert_eq!(ask(&api, &carol, &ids[0]).await.status, 303);
    // The admitted twin: another person asks about the same flare.
    let dave = api.session("dave").await;
    assert_eq!(ask(&api, &dave, last).await.status, 303);
}
