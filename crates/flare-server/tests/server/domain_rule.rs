//! A session, a login code and a token made under one `domain` rule, on a
//! site that restarts with another rule. Each credential remembers the
//! domain that admitted it, and a `domain` rule refuses one that another
//! rule admitted: the pages ask the person to sign in again, and the API
//! answers as it does for an expired credential.
//!
//! CI's logs are public, so a failure here prints a path, a status and a
//! code, and never a cookie, a code, a token or a reply's body.

use crate::admit::{Held, Kept, code_for, misjudged};
use crate::fake_proxy::{DOMAIN as PROXY_DOMAIN, Sign};
use crate::hosted::Hosted;
use crate::proxied::Proxied;
use flare_auth_oidc::{Admit, DomainRule, Reach, WorkspaceDomain};
use flare_core::memory::MemoryTokenStore;
use serde_json::{Value, json};
use std::sync::Arc;

/// What a page answers a session that needs a new sign-in.
const PAGE_SIGN_IN: (u16, Option<&str>) = (401, Some("auth::sign_in_needed"));
/// What the API answers a session or token that needs a new sign-in.
const API_SIGN_IN: (u16, Option<&str>) = (401, Some("flare::tokens::sign_in_needed"));
/// What the exchange answers a refused login code.
const CODE_REFUSED: (u16, Option<&str>) = (403, Some("flare::tokens::code_refused"));

/// The rule that admits every account of `domain`.
fn domain(domain: &str) -> Admit {
    Admit::Domain(DomainRule::new(
        WorkspaceDomain::try_from(domain).unwrap(),
        Reach::Everything,
    ))
}

/// The rule that admits every verified account.
fn anyone() -> Admit {
    Admit::Anyone(Reach::Everything)
}

/// The status and the problem code of `reply`.
fn answer(reply: &crate::harness::Reply) -> (u16, Option<String>) {
    (reply.status, reply.code())
}

/// Exchanges `code` for a token labelled `label` on `site`, and returns the
/// reply's status and the token, when one was issued.
async fn exchanged(
    site: &Hosted,
    code: &str,
    label: &str,
) -> (u16, Option<String>, Option<String>) {
    let body = json!({"code": code, "label": label}).to_string();
    let reply = site
        .request("POST", "/api/tokens/exchange")
        .body("application/json", body.into_bytes())
        .send()
        .await;
    let token = serde_json::from_str::<Value>(&reply.body)
        .ok()
        .and_then(|issued| issued["token"].as_str().map(str::to_owned));
    (reply.status, reply.code(), token)
}

/// Signs `name` in on `site`, which signs Google accounts in with the `hd`
/// claim `hd`, and returns their session, a login code that is not yet
/// used, and a token.
async fn signed_in(kept: &Kept, site: &Hosted, name: &str, hd: Option<&str>) -> Held {
    kept.fake.set_hd(hd.map(|hd| json!(hd)));
    let cookie = site.sign_in_as(name).await;
    let first = code_for(site, &cookie).await;
    let (status, _, token) = exchanged(site, &first, "first").await;
    assert_eq!(status, 201, "the first exchange's status");
    let code = code_for(site, &cookie).await;
    Held {
        cookie,
        code,
        token: token.expect("the exchange issues a token"),
    }
}

/// What `site` answers `held`'s session on `/mine` and on `/api/inbox`, and
/// its token on the owner's share list.
async fn answers(site: &Hosted, held: &Held) -> [(u16, Option<String>); 3] {
    let mine = site.get("/mine").cookie(&held.cookie).send().await;
    let inbox = site
        .get("/api/inbox")
        .cookie(&held.cookie)
        .same_origin()
        .send()
        .await;
    let shares = site
        .get("/api/shares?scope=mine")
        .bearer(&held.token)
        .send()
        .await;
    [answer(&mine), answer(&inbox), answer(&shares)]
}

/// `answer` as a status and a borrowed code, to compare with a constant.
fn borrowed(answer: &(u16, Option<String>)) -> (u16, Option<&str>) {
    (answer.0, answer.1.as_deref())
}

#[tokio::test]
async fn a_session_made_under_one_domain_rule_is_asked_to_sign_in_after_a_restart_under_another() {
    let kept = Kept::new().await;
    let mut before = kept.serve_under(domain("a.example")).await;
    let held = signed_in(&kept, &before, "alice", Some("a.example")).await;
    let [mine, inbox, _] = answers(&before, &held).await;
    assert_eq!((mine.0, inbox.0), (200, 200), "/mine and /api/inbox before");
    before.stop().await;

    let after = kept.serve_under(domain("b.example")).await;
    let [mine, inbox, _] = answers(&after, &held).await;
    assert_eq!(borrowed(&mine), PAGE_SIGN_IN, "/mine after");
    assert_eq!(borrowed(&inbox), API_SIGN_IN, "/api/inbox after");
}

#[tokio::test]
async fn a_token_made_under_one_domain_rule_needs_a_sign_in_after_a_restart_under_another() {
    let kept = Kept::new().await;
    let mut before = kept.serve_under(domain("a.example")).await;
    let held = signed_in(&kept, &before, "alice", Some("a.example")).await;
    let [_, _, shares] = answers(&before, &held).await;
    assert_eq!(shares.0, 200, "/api/shares before");
    before.stop().await;

    let after = kept.serve_under(domain("b.example")).await;
    let [_, _, shares] = answers(&after, &held).await;
    assert_eq!(borrowed(&shares), API_SIGN_IN, "/api/shares after");
}

#[tokio::test]
async fn a_login_code_made_under_one_domain_rule_is_refused_after_a_restart_under_another() {
    let kept = Kept::new().await;
    let mut before = kept.serve_under(domain("a.example")).await;
    let held = signed_in(&kept, &before, "alice", Some("a.example")).await;
    before.stop().await;

    let after = kept.serve_under(domain("b.example")).await;
    let (status, code, token) = exchanged(&after, &held.code, "second").await;
    assert_eq!(
        (status, code.as_deref()),
        CODE_REFUSED,
        "the exchange after"
    );
    assert!(token.is_none(), "the refused exchange issued a token");
}

#[tokio::test]
async fn a_session_and_a_token_made_under_anyone_are_refused_after_a_restart_under_a_domain_rule() {
    let kept = Kept::new().await;
    let mut before = kept.serve_under(anyone()).await;
    let held = signed_in(&kept, &before, "alice", Some("a.example")).await;
    let [mine, _, shares] = answers(&before, &held).await;
    assert_eq!(
        (mine.0, shares.0),
        (200, 200),
        "/mine and /api/shares before"
    );
    before.stop().await;

    let after = kept.serve_under(domain("a.example")).await;
    let [mine, inbox, shares] = answers(&after, &held).await;
    assert_eq!(borrowed(&mine), PAGE_SIGN_IN, "/mine after");
    assert_eq!(borrowed(&inbox), API_SIGN_IN, "/api/inbox after");
    assert_eq!(borrowed(&shares), API_SIGN_IN, "/api/shares after");
    let (status, code, _) = exchanged(&after, &held.code, "second").await;
    assert_eq!(
        (status, code.as_deref()),
        CODE_REFUSED,
        "the exchange after"
    );
}

#[tokio::test]
async fn a_session_and_a_token_made_under_a_domain_rule_still_work_after_a_restart_under_anyone() {
    let kept = Kept::new().await;
    let mut before = kept.serve_under(domain("a.example")).await;
    let held = signed_in(&kept, &before, "alice", Some("a.example")).await;
    before.stop().await;

    let after = kept.serve_under(anyone()).await;
    let [mine, inbox, shares] = answers(&after, &held).await;
    assert_eq!(
        (mine.0, inbox.0, shares.0),
        (200, 200, 200),
        "/mine, /api/inbox and /api/shares after"
    );
    let (status, _, _) = exchanged(&after, &held.code, "second").await;
    assert_eq!(status, 201, "the exchange after");
}

#[tokio::test]
async fn every_route_answers_a_person_the_unchanged_domain_rule_admits_after_a_restart() {
    let kept = Kept::new().await;
    let mut before = kept.serve_under(domain("a.example")).await;
    let held = signed_in(&kept, &before, "alice", Some("a.example")).await;
    let body = json!({
        "title": "Sailings",
        "format": "markdown",
        "content": "One sails.\n",
        "with": [],
        "re": [],
    })
    .to_string();
    let shared = before
        .request("POST", "/api/shares")
        .bearer(&held.token)
        .body("application/json", body.into_bytes())
        .send()
        .await;
    assert_eq!(shared.status, 201, "the share's status");
    let shared: Value = serde_json::from_str(&shared.body).unwrap();
    let id = shared["share"]["id"].as_str().unwrap().to_owned();
    before.stop().await;

    let after = kept.serve_under(domain("a.example")).await;
    let request = |method: &str, path: &str| after.request(method, path);
    // This site has no usage page.
    let served = |pattern: &str| pattern != "/flare/usage";
    let wrong = misjudged(&request, served, &id, (&held, true)).await;
    assert!(wrong.is_empty(), "{}", wrong.join("; "));
}

#[tokio::test]
async fn a_flare_token_made_behind_a_proxys_domain_rule_needs_a_sign_in_after_the_rule_names_another_domain()
 {
    let tokens = Arc::new(MemoryTokenStore::default());
    let rules = (domain(PROXY_DOMAIN), domain(PROXY_DOMAIN));
    let before = Proxied::launch_on(|config| config, rules, Arc::clone(&tokens)).await;
    let token = before.flare_token(&before.fake.token(Sign::Rs256)).await;
    let mine = before
        .get("/api/shares?scope=mine")
        .bearer(&token)
        .send()
        .await;
    assert_eq!(mine.status, 200, "/api/shares before");

    let rules = (domain("b.example"), domain("b.example"));
    let after = Proxied::launch_on(|config| config, rules, tokens).await;
    let mine = after
        .get("/api/shares?scope=mine")
        .bearer(&token)
        .send()
        .await;
    assert_eq!(borrowed(&answer(&mine)), API_SIGN_IN, "/api/shares after");
}

/// The multipart boundary of an HTML share's upload.
const BOUNDARY: &str = "flare-test-domain-rule";

/// The address on `site`'s content host of the view that `held`'s person
/// gets of their own new HTML share, after checking that the content host
/// serves it.
async fn own_view(site: &Hosted, held: &Held) -> String {
    let share = json!({
        "title": "Plan",
        "format": "html",
        "content": "",
        "with": [],
        "re": [],
    });
    let body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"share\"\r\nContent-Type: application/json\r\n\r\n{share}\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"html\"; filename=\"plan.html\"\r\nContent-Type: text/html\r\n\r\n<!doctype html><title>Plan</title>\r\n--{BOUNDARY}--\r\n"
    );
    let uploaded = site
        .request("POST", "/api/shares")
        .bearer(&held.token)
        .body(
            &format!("multipart/form-data; boundary={BOUNDARY}"),
            body.into_bytes(),
        )
        .send()
        .await;
    assert_eq!(uploaded.status, 201, "the upload's status");
    let shared: Value = serde_json::from_str(&uploaded.body).unwrap();
    let id = shared["share"]["id"].as_str().unwrap().to_owned();
    let page = site
        .get(&format!("/s/{id}"))
        .cookie(&held.cookie)
        .send()
        .await;
    assert_eq!(page.status, 200, "the reading page's status");
    let at = page.body.find("/v/").expect("the page frames a view");
    let end = at + page.body[at..].find('"').expect("the frame's source ends");
    let path = page.body[at..end].replace("&amp;", "&");
    assert_eq!(viewed(site, &path).await, 200, "the view before");
    path
}

/// The status of the content host's answer to the frame's request for
/// `path`.
async fn viewed(site: &Hosted, path: &str) -> u16 {
    site.request("GET", path)
        .host(&format!("content.localhost:{}", site.port))
        .header("Sec-Fetch-Dest", "iframe")
        .send()
        .await
        .status
}

#[tokio::test]
async fn a_view_made_under_one_domain_rule_is_not_served_after_a_restart_under_another() {
    let kept = Kept::new().await;
    let mut before = kept.serve_html(domain("a.example")).await;
    let held = signed_in(&kept, &before, "alice", Some("a.example")).await;
    let path = own_view(&before, &held).await;
    before.stop().await;

    let after = kept.serve_html(domain("b.example")).await;
    assert_eq!(viewed(&after, &path).await, 404, "the view after");
}

#[tokio::test]
async fn a_view_made_under_anyone_is_not_served_after_a_restart_under_a_domain_rule() {
    let kept = Kept::new().await;
    let mut before = kept.serve_html(anyone()).await;
    let held = signed_in(&kept, &before, "alice", Some("a.example")).await;
    let path = own_view(&before, &held).await;
    before.stop().await;

    let after = kept.serve_html(domain("a.example")).await;
    assert_eq!(viewed(&after, &path).await, 404, "the view after");
}

#[tokio::test]
async fn a_view_made_under_a_domain_rule_is_served_after_a_restart_under_the_same_rule() {
    let kept = Kept::new().await;
    let mut before = kept.serve_html(domain("a.example")).await;
    let held = signed_in(&kept, &before, "alice", Some("a.example")).await;
    let path = own_view(&before, &held).await;
    before.stop().await;

    let after = kept.serve_html(domain("a.example")).await;
    assert_eq!(viewed(&after, &path).await, 200, "the view after");
}
