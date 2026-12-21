//! Plan tests 2, 3, 4 and 18: the reply headers, the credential each route
//! needs and credentialed cross-site requests.

use crate::harness::Reply;
use crate::hosted::{HOME_PATH, Hosted, SESSION};
use std::collections::BTreeSet;

/// The path of a route pattern with each variable segment filled in.
fn concrete(pattern: &str) -> String {
    let mut path = String::new();
    for (at, segment) in pattern.split('/').enumerate() {
        if at > 0 {
            path.push('/');
        }
        path.push_str(if segment.starts_with('<') {
            "kitchen"
        } else {
            segment
        });
    }
    path
}

/// Every route of the hosted site, as its method and pattern.
fn hosted_routes() -> impl Iterator<Item = (&'static str, &'static str)> {
    include_str!("../support/hosted_routes.txt")
        .lines()
        .filter_map(|line| {
            let mut parts = line.split(' ');
            Some((parts.next()?, parts.next()?))
        })
}

/// Asserts that a hosted `reply` carries HSTS and the eight headers, once
/// each. A page that loads a built script widens the policy, so only its
/// start is fixed.
fn assert_hosted_headers(reply: &Reply, what: &str) {
    assert_eq!(
        reply.all("strict-transport-security"),
        vec!["max-age=63072000"],
        "HSTS on {what} ({})",
        reply.status
    );
    let policy = reply.all("content-security-policy");
    assert!(
        policy.len() == 1 && policy[0].starts_with("default-src 'none'"),
        "the policy on {what} ({}): {policy:?}",
        reply.status
    );
    for (name, value) in [
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "same-origin"),
        ("cache-control", "no-store"),
        ("cross-origin-resource-policy", "same-origin"),
        ("cross-origin-opener-policy", "same-origin"),
        ("x-frame-options", "DENY"),
        ("x-dns-prefetch-control", "off"),
    ] {
        assert_eq!(
            reply.all(name),
            vec![value],
            "{name} on {what} ({})",
            reply.status
        );
    }
}

#[tokio::test]
async fn every_hosted_route_and_every_error_status_carries_hsts_the_policy_and_the_seven_other_headers()
 {
    let hosted = Hosted::start().await;
    let cookie = hosted.sign_in().await;
    let mut seen = BTreeSet::new();
    for (method, pattern) in hosted_routes() {
        let path = concrete(pattern);
        let call = hosted.request(method, &path).same_origin();
        for reply in [call.clone().send().await, call.cookie(&cookie).send().await] {
            assert_hosted_headers(&reply, &format!("{method} {pattern}"));
            seen.insert(reply.status);
        }
    }
    let errors = [
        hosted.get("/nowhere").send().await,
        hosted.request("DELETE", "/up").same_origin().send().await,
        hosted.get("/auth/oidc/start").send().await,
        hosted.get("/up").host("evil.example:80").send().await,
        hosted.get(HOME_PATH).send().await,
        hosted
            .get("/up")
            .header("X-Filler", &"a".repeat(40 * 1024))
            .send()
            .await,
    ];
    for reply in &errors {
        assert_hosted_headers(reply, "an error");
        seen.insert(reply.status);
    }
    for status in [200, 303, 400, 401, 403, 404, 405, 431] {
        assert!(
            seen.contains(&status),
            "no reply had status {status}: {seen:?}"
        );
    }
}

#[tokio::test]
async fn a_client_of_the_hosted_site_that_asks_for_json_gets_a_problem_document_with_the_code() {
    let hosted = Hosted::start().await;
    let reply = hosted
        .get("/nowhere")
        .header("Accept", "application/json")
        .send()
        .await;
    assert_eq!(reply.status, 404);
    assert_eq!(
        reply.header("content-type"),
        Some("application/problem+json")
    );
    let problem: serde_json::Value = serde_json::from_str(&reply.body).unwrap();
    assert_eq!(problem["status"], 404);
    assert_eq!(problem["code"], "request::not_found");
    let html = hosted.get("/nowhere").send().await;
    assert_eq!(
        html.header("content-type"),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(html.code().as_deref(), Some("request::not_found"));
}

#[tokio::test]
async fn every_hosted_page_that_needs_a_session_answers_401_without_a_good_one_and_serves_with_one()
{
    let hosted = Hosted::start().await;
    let good = hosted.sign_in().await;
    let mut guarded = 0;
    for line in include_str!("../support/hosted_routes.txt").lines() {
        let parts: Vec<&str> = line.split(' ').collect();
        let &[method, pattern, "session"] = parts.as_slice() else {
            continue;
        };
        guarded += 1;
        let path = concrete(pattern);
        let call = hosted.request(method, &path).same_origin();
        for (what, sent) in [
            ("no cookie", call.clone()),
            (
                "an unknown session",
                call.clone().cookie(&format!("{SESSION}=no-such-session")),
            ),
        ] {
            let reply = sent.send().await;
            assert_eq!(
                (reply.status, reply.code().as_deref()),
                (401, Some("auth::sign_in_needed")),
                "{what} on {method} {pattern}"
            );
        }
        let admitted = call.cookie(&good).send().await;
        assert!(
            admitted.status != 401 && admitted.status < 500,
            "the admitted twin of {method} {pattern}: {}",
            admitted.status
        );
    }
    assert!(guarded >= 5, "only {guarded} routes need a session");
}

#[tokio::test]
async fn a_credentialed_request_that_loads_a_hosted_page_into_a_frame_is_refused() {
    let hosted = Hosted::start().await;
    let cookie = hosted.sign_in().await;
    for dest in ["iframe", "frame"] {
        for path in [HOME_PATH, "/mine"] {
            for site in ["cross-site", "same-origin"] {
                let reply = hosted
                    .get(path)
                    .cookie(&cookie)
                    .header("Sec-Fetch-Dest", dest)
                    .header("Sec-Fetch-Site", site)
                    .header("Sec-Fetch-Mode", "navigate")
                    .send()
                    .await;
                assert_eq!(reply.status, 403, "{path} into {dest} from {site}");
                assert_eq!(reply.code().as_deref(), Some("request::framed"));
            }
        }
    }
    let unsigned = hosted
        .get(HOME_PATH)
        .header("Sec-Fetch-Dest", "iframe")
        .send()
        .await;
    assert_eq!(unsigned.code().as_deref(), Some("auth::sign_in_needed"));
    let top = hosted
        .get(HOME_PATH)
        .cookie(&cookie)
        .header("Sec-Fetch-Dest", "document")
        .header("Sec-Fetch-Site", "cross-site")
        .header("Sec-Fetch-Mode", "navigate")
        .send()
        .await;
    assert_eq!(top.status, 200, "{}", top.body);
}

#[tokio::test]
async fn a_credentialed_cross_site_request_to_the_hosted_site_is_refused_unless_it_is_a_navigation()
{
    let hosted = Hosted::start().await;
    let cookie = hosted.sign_in().await;
    for mode in [
        Some("no-cors"),
        Some("cors"),
        Some("same-origin"),
        Some("websocket"),
        None,
    ] {
        for path in ["/flare/style.css", HOME_PATH] {
            let mut call = hosted
                .get(path)
                .cookie(&cookie)
                .header("Sec-Fetch-Site", "cross-site");
            if let Some(mode) = mode {
                call = call.header("Sec-Fetch-Mode", mode);
            }
            let reply = call.send().await;
            assert_eq!(reply.status, 403, "{path} in mode {mode:?}");
            assert_eq!(reply.code().as_deref(), Some("request::cross_site"));
        }
    }
    let no_credential = hosted
        .get("/flare/style.css")
        .header("Sec-Fetch-Site", "cross-site")
        .header("Sec-Fetch-Mode", "no-cors")
        .send()
        .await;
    assert_eq!(no_credential.status, 200);
    for (site, mode) in [
        ("cross-site", "navigate"),
        ("same-origin", "no-cors"),
        ("none", "navigate"),
        ("same-site", "no-cors"),
    ] {
        let reply = hosted
            .get(HOME_PATH)
            .cookie(&cookie)
            .header("Sec-Fetch-Site", site)
            .header("Sec-Fetch-Mode", mode)
            .send()
            .await;
        assert_eq!(
            reply.status, 200,
            "Sec-Fetch-Site {site}, Sec-Fetch-Mode {mode}"
        );
    }
}
