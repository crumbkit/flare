//! The confirmation page of `/cli/login`: the GET draws the page and issues
//! no login code, and only a same-origin post of Allow from that page, made
//! within 5 minutes and once, sends a login code to the CLI's listener.
//! Failures name the kind of answer and never print a code, a form token
//! or a session.

use crate::api::{Api, CLI_CODE, CLI_PORT, STATE, code_in, page_form};
use crate::harness::Reply;
use std::time::Duration;
use url::Url;

/// What the reply is, by kind: its status, whether it redirects to the
/// CLI's listener, and whether that redirect carries a login code.
fn kind(reply: &Reply) -> (u16, bool, bool) {
    let location = reply.header("location").and_then(|at| Url::parse(at).ok());
    let to_listener = location
        .as_ref()
        .is_some_and(|at| at.host_str() == Some("127.0.0.1"));
    let with_code = location
        .as_ref()
        .is_some_and(|at| at.query_pairs().any(|(key, _)| key == "code"));
    (reply.status, to_listener, with_code)
}

/// The expired page: 410, no redirect, and the record's heading.
fn assert_expired(reply: &Reply, case: &str) {
    assert_eq!(kind(reply), (410, false, false), "{case}");
    for words in [
        "<title>Sign-in page expired \u{2013} ",
        "This sign-in page has expired or was already used",
        "This page did not sign in the <code>flare</code> command.",
        "A sign-in page works once, and only for 5 minutes after it opens. Run <code>flare login</code> again in your terminal to get a new page.",
        "If the command already signed in, its terminal says so, and you need do nothing.",
    ] {
        assert!(
            reply.body.contains(words),
            "{case}: the page lacks {words:?}"
        );
    }
}

/// The confirmation page's form pairs with `answer`.
fn answered(page: &Reply, answer: &str) -> Vec<(String, String)> {
    let mut pairs = page_form(page);
    pairs.push(("answer".to_owned(), answer.to_owned()));
    pairs
}

/// Posts `pairs` to `/cli/login` with `cookie` from the site's own page,
/// with the Origin and `Sec-Fetch-Site` that a browser sends under the
/// confirmation page's Referrer-Policy.
async fn post(api: &Api, cookie: &str, pairs: &[(String, String)]) -> Reply {
    let page = api.cli_login(Some(cookie)).await;
    api.hosted
        .request("POST", "/cli/login")
        .cookie(cookie)
        .browser_post_under(page.header("referrer-policy"))
        .form(pairs)
        .send()
        .await
}

#[tokio::test]
async fn the_cli_login_link_draws_the_confirmation_page_and_issues_no_login_code() {
    let api = Api::start().await;
    let cookie = api.session("alice").await;
    let page = api.cli_login(Some(&cookie)).await;
    assert_eq!(kind(&page), (200, false, false), "the GET");
    for words in [
        "<title>Sign in the flare command \u{2013} ",
        "Sign in the flare command on this computer?",
        "A <code>flare login</code> command is asking to use your ",
        " account. Press Allow only if you started it on this computer just now and the code below matches the code in your terminal.",
        "alice@example.com",
        "What you can do on this site, such as sharing flares, reading the flares shared with you, and commenting.",
        "90 days, until ",
        "<code>flare logout</code> on this computer ends it sooner.",
        CLI_CODE,
        "Your terminal shows a code too. It must be the same.",
        "If you press Allow, <code>flare</code> saves a token on this computer. A token is a secret key that lets <code>flare</code> use your account without opening a browser. Allow works only in a browser on the same computer as the terminal.",
        "Cancel stops this sign-in.",
        "method=\"post\" action=\"/cli/login\"",
        "value=\"allow\" autofocus>Allow</button>",
        "value=\"cancel\">Cancel</button>",
    ] {
        assert!(page.body.contains(words), "the page lacks {words:?}");
    }
    // flare's own sign-in has no sign-out address, so the page offers no
    // other account.
    assert!(
        !page.body.contains("Use another account"),
        "the page offers another account"
    );
    for word in ["authoriz", "OAuth", "loopback", "port", "PKCE", "callback"] {
        let lower = page.body.to_lowercase();
        let shown = lower
            .split('<')
            .filter_map(|piece| piece.split_once('>').map(|(_, text)| text))
            .any(|text| text.contains(&word.to_lowercase()));
        assert!(!shown, "the page's text says {word:?}");
    }
    assert!(
        page.header("cache-control")
            .is_some_and(|value| value.contains("no-store")),
        "the page is not kept by the browser's cache"
    );
    // Browsers apply `form-action` to the redirect that answers the post,
    // so the policy names the command's listener and no other.
    let policy = page.header("content-security-policy").unwrap_or_default();
    let listener = format!("form-action 'self' http://127.0.0.1:{CLI_PORT};");
    assert!(
        policy.contains(&listener),
        "the policy's form-action: {policy}"
    );
    let inbox = api.hosted.get("/inbox").cookie(&cookie).send().await;
    let other = inbox.header("content-security-policy").unwrap_or_default();
    assert!(
        other.contains("form-action 'self';"),
        "the inbox's form-action: {other}"
    );
}

#[tokio::test]
async fn a_post_of_the_confirmation_form_from_another_site_is_refused_and_the_page_still_works() {
    let api = Api::start().await;
    let cookie = api.session("alice").await;
    let page = api.cli_login(Some(&cookie)).await;
    let pairs = answered(&page, "allow");
    for (case, origin, site) in [
        ("another site", "https://elsewhere.example", "cross-site"),
        ("a sibling site", "https://other.example.com", "same-site"),
        ("no fetch metadata", api.origin(), ""),
    ] {
        let mut call = api
            .hosted
            .request("POST", "/cli/login")
            .cookie(&cookie)
            .header("Origin", origin);
        if !site.is_empty() {
            call = call.header("Sec-Fetch-Site", site);
        }
        let reply = call.form(&pairs).send().await;
        assert_eq!(kind(&reply), (403, false, false), "{case}");
        assert_eq!(reply.code().as_deref(), Some("request::origin"), "{case}");
    }
    let allowed = post(&api, &cookie, &pairs).await;
    assert_eq!(kind(&allowed), (303, true, true), "the page's own post");
}

#[tokio::test]
async fn allow_issues_one_login_code_and_a_second_allow_from_the_page_gets_the_expired_page() {
    let api = Api::start().await;
    let cookie = api.session("alice").await;
    let page = api.cli_login(Some(&cookie)).await;
    let pairs = answered(&page, "allow");
    let allowed = post(&api, &cookie, &pairs).await;
    let code = code_in(&allowed);
    let (status, issued) = api.exchange(&code, "studio").await;
    assert_eq!(status, 201, "the exchange of the code Allow gave");
    assert_eq!(issued["owner"], "alice@example.com");
    for case in ["a second Allow", "a third Allow"] {
        assert_expired(&post(&api, &cookie, &pairs).await, case);
    }
    let cancel = answered(&page, "cancel");
    assert_expired(&post(&api, &cookie, &cancel).await, "Cancel after Allow");
}

#[tokio::test]
async fn an_allow_more_than_5_minutes_after_the_page_was_drawn_gets_the_expired_page() {
    let api = Api::start().await;
    let cookie = api.session("alice").await;
    let late = answered(&api.cli_login(Some(&cookie)).await, "allow");
    let timely = answered(&api.cli_login(Some(&cookie)).await, "allow");
    api.hosted.time.advance(Duration::from_secs(4 * 60 + 50));
    let allowed = post(&api, &cookie, &timely).await;
    assert_eq!(
        kind(&allowed),
        (303, true, true),
        "an Allow within 5 minutes"
    );
    api.hosted.time.advance(Duration::from_secs(11));
    assert_expired(
        &post(&api, &cookie, &late).await,
        "an Allow after 5 minutes",
    );
}

#[tokio::test]
async fn cancel_sends_the_listener_the_cancel_mark_and_no_code_and_the_page_is_spent() {
    let api = Api::start().await;
    let cookie = api.session("alice").await;
    let page = api.cli_login(Some(&cookie)).await;
    let cancelled = post(&api, &cookie, &answered(&page, "cancel")).await;
    assert_eq!(kind(&cancelled), (303, true, false), "Cancel");
    let location = Url::parse(cancelled.header("location").unwrap()).unwrap();
    assert_eq!(location.port(), Some(CLI_PORT), "the listener's port");
    assert_eq!(location.path(), "/callback", "the listener's path");
    let pairs: Vec<(String, String)> = location.query_pairs().into_owned().collect();
    assert_eq!(
        pairs,
        vec![
            ("state".to_owned(), STATE.to_owned()),
            ("cancelled".to_owned(), "1".to_owned()),
        ],
        "the redirect's query"
    );
    assert_expired(
        &post(&api, &cookie, &answered(&page, "allow")).await,
        "Allow after Cancel",
    );
}

#[tokio::test]
async fn a_form_posted_with_another_persons_session_or_no_token_issues_no_code_and_leaves_the_page_working()
 {
    let api = Api::start().await;
    let alice = api.session("alice").await;
    let bob = api.session("bob").await;
    let page = api.cli_login(Some(&alice)).await;
    let pairs = answered(&page, "allow");
    assert_expired(
        &post(&api, &bob, &pairs).await,
        "bob's post of alice's page",
    );
    // Bob's post does not use up alice's page.
    let allowed = post(&api, &alice, &pairs).await;
    assert_eq!(
        kind(&allowed),
        (303, true, true),
        "alice's post after bob's"
    );
    let bare = [("answer".to_owned(), "allow".to_owned())];
    assert_expired(&post(&api, &alice, &bare).await, "a post with no token");
}

#[tokio::test]
async fn a_post_of_the_confirmation_form_with_no_session_issues_no_code() {
    let api = Api::start().await;
    let cookie = api.session("alice").await;
    let page = api.cli_login(Some(&cookie)).await;
    let reply = api
        .hosted
        .request("POST", "/cli/login")
        .same_origin()
        .form(&answered(&page, "allow"))
        .send()
        .await;
    assert_eq!(kind(&reply), (401, false, false), "a post with no session");
}

#[tokio::test]
async fn the_confirmation_pages_allow_button_shows_the_focus_ring_whenever_it_has_focus() {
    // WebKit does not count autofocus as focus-visible, so the rule uses
    // :focus for the page's autofocused Allow alone.
    let api = Api::start().await;
    let cookie = api.session("alice").await;
    let page = api.cli_login(Some(&cookie)).await;
    assert!(
        page.body.contains(
            "<div class=\"acts\"><button class=\"btn\" type=\"submit\" name=\"answer\" value=\"allow\" autofocus>Allow</button>"
        ),
        "Allow is the autofocused button in the page's acts"
    );
    let (_, rest) = page
        .body
        .split_once("<link rel=\"stylesheet\" href=\"")
        .expect("a stylesheet link");
    let address = rest.split_once('"').expect("a closed link").0;
    let css = api.hosted.get(address).send().await;
    assert_eq!(css.status, 200, "the stylesheet's status");
    let rule = ".gate .acts .btn[autofocus]:focus { outline: 2px solid var(--accent); outline-offset: 2px; }";
    assert!(
        css.body.contains(rule),
        "the stylesheet holds Allow's :focus ring"
    );
    let other = css
        .body
        .lines()
        .filter(|line| line.contains(":focus {") || line.contains(":focus,"))
        .count();
    assert_eq!(
        other, 1,
        "no other rule of the stylesheet uses plain :focus"
    );
}
