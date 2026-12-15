//! `flare recipients list` and `flare recipients forget` against a fake
//! share API: what each sends and what it prints.
#![cfg(test)]

#[path = "support/api.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "the fake API is test support"
)]
pub mod api;
#[path = "../../flare-auth-loopback/tests/support/scratch.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::new_without_default,
    reason = "the scratch directory is flare-auth-loopback's test support, and these tests use part of it"
)]
pub mod loopback_scratch;
#[path = "support/run.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::new_without_default,
    reason = "the run helper is test support, and each test file uses part of it"
)]
pub mod run;

use api::{FakeApi, Fakes as _, problem};
use run::Home;
use serde_json::json;

fn logged_in(api: &FakeApi) -> Home {
    let home = Home::new();
    api.issue();
    home.sharing(&["login", &api.origin]).assert_ok();
    home
}

#[test]
fn recipients_list_reads_the_callers_past_recipients_and_prints_them() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "GET",
        "/api/recipients",
        200,
        &json!({"items": [
            {"person": "mei@example.org", "last_shared": "2026-12-10T09:00:00Z", "shares": 4},
            {"person": "jo@example.org", "last_shared": "2026-12-01T09:00:00Z", "shares": 1},
        ]}),
    );
    let listed = home.sharing(&["recipients", "list", "--json"]);
    listed.assert_ok();
    assert!(
        listed.stdout.contains("mei@example.org"),
        "{}",
        listed.all()
    );
    assert!(listed.stdout.contains("jo@example.org"), "{}", listed.all());
    let sent = &api.requests_to("/api/recipients")[0];
    assert_eq!(sent.method, "GET");
    assert!(sent.target.contains("limit=20"), "{}", sent.target);
}

#[test]
fn recipients_list_sends_like_as_the_query() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route("GET", "/api/recipients", 200, &json!({"items": []}));
    home.sharing(&["recipients", "list", "--like", "mei@"])
        .assert_ok();
    let sent = &api.requests_to("/api/recipients")[0];
    assert!(sent.target.contains("q=mei%40"), "{}", sent.target);
}

#[test]
fn recipients_list_keeps_the_servers_code_for_a_query_that_is_too_long() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "GET",
        "/api/recipients",
        400,
        &problem("flare::requests::bad_query", 400, &api.origin),
    );
    home.sharing(&["recipients", "list", "--like", "x"])
        .assert_failed("flare::requests::bad_query");
}

#[test]
fn recipients_forget_deletes_the_person_and_prints_that_it_was_forgotten() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "DELETE",
        "/api/recipients/mei%40example.org",
        200,
        &json!({"person": "mei@example.org", "forgotten": true}),
    );
    let ran = home.sharing(&["recipients", "forget", "mei@example.org", "--yes", "--json"]);
    ran.assert_ok();
    assert!(ran.stdout.contains("\"forgotten\":true"), "{}", ran.all());
    let sent = api.requests_to("/api/recipients/mei%40example.org");
    assert_eq!(sent[0].method, "DELETE");
}

#[test]
fn recipients_forget_keeps_the_servers_code_for_a_name_that_is_not_a_username() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "DELETE",
        "/api/recipients/mei%40example.org",
        400,
        &problem("flare::recipients::not_a_username", 400, &api.origin),
    );
    home.sharing(&["recipients", "forget", "mei@example.org", "--yes"])
        .assert_failed("flare::recipients::not_a_username");
}
