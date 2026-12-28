//! `flare delete` against a fake share API and a fake Keychain: it reads
//! the share before it asks, sends `DELETE /api/shares/<id>` only with
//! `--yes`, sends no request at all with `--no-input` and no `--yes`, and
//! says on standard error when the server goes on deleting after its
//! answer. A share whose delete stopped gets the question that finishes it.
#![cfg(test)]
#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "BASE-5: test code"))]

#[path = "support/api.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "the fake API is test support"
)]
pub mod api;
#[path = "support/scratch.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::new_without_default,
    reason = "the scratch directory is shared test support, and these tests use part of it"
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

use api::{FLARE, FakeApi, Fakes as _, problem};
use run::Home;
use serde_json::{Value, json};

/// A home whose person is logged in to `api`.
fn logged_in(api: &FakeApi) -> Home {
    let home = Home::new();
    api.issue();
    home.sharing(&["login", &api.origin]).assert_ok();
    home
}

/// The share as `GET /api/shares/<id>` sends it to a caller in `role`.
fn opened(role: &str) -> Value {
    json!({
        "share": {
            "id": FLARE,
            "title": "Budget review",
            "format": "markdown",
            "owner": "ana@example.org",
            "role": role,
            "version": 4,
            "created": "2026-11-23T10:00:00Z",
        },
        "version": 4,
        "content": "# Budget review",
    })
}

fn deleted(finished: bool) -> Value {
    let (items, files) = if finished { (37, 3) } else { (0, 0) };
    json!({"id": FLARE, "items_deleted": items, "files_deleted": files, "finished": finished})
}

fn path() -> String {
    format!("/api/shares/{FLARE}")
}

#[test]
fn with_no_input_and_no_yes_it_sends_no_request() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    let before = api.requests().len();
    home.sharing(&["delete", FLARE, "--no-input"])
        .assert_failed("flare::confirmation::needs_yes");
    assert_eq!(api.requests().len(), before);
}

#[test]
fn the_owner_deletes_only_with_yes_and_gets_what_it_removed() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route("GET", &path(), 200, &opened("owner"));
    let declined = home.sharing(&["delete", FLARE]);
    assert_eq!(declined.code, Some(1), "{}", declined.all());
    assert!(
        api.requests_to(&path()).iter().all(|r| r.method == "GET"),
        "{:?}",
        api.requests_to(&path())
    );
    api.route("GET", &path(), 200, &opened("owner"));
    api.route("DELETE", &path(), 200, &deleted(true));
    let ran = home.sharing(&["delete", FLARE, "--yes", "--json"]);
    ran.assert_ok();
    let document: Value = serde_json::from_str(&ran.stdout).unwrap();
    assert_eq!(document["data"], deleted(true), "{}", ran.all());
    assert!(!ran.stdout.contains("Budget review"), "{}", ran.all());
    let sent: Vec<String> = api
        .requests_to(&path())
        .iter()
        .map(|r| r.method.clone())
        .collect();
    assert_eq!(sent.last().map(String::as_str), Some("DELETE"));
}

#[test]
fn a_reader_is_refused_as_for_a_missing_share_before_any_delete() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route("GET", &path(), 200, &opened("reader"));
    home.sharing(&["delete", FLARE, "--yes"])
        .assert_failed("flare::shares::not_found");
    assert!(
        api.requests_to(&path()).iter().all(|r| r.method == "GET"),
        "{:?}",
        api.requests_to(&path())
    );
}

#[test]
fn a_stopped_delete_is_finished_by_the_same_command() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "GET",
        &path(),
        410,
        &problem("flare::shares::deleting", 410, &api.origin),
    );
    api.route("DELETE", &path(), 200, &deleted(true));
    home.sharing(&["delete", FLARE, "--yes"]).assert_ok();
    assert_eq!(
        api.requests_to(&path()).last().map(|r| r.method.clone()),
        Some("DELETE".to_owned())
    );
}

#[test]
fn a_delete_that_the_server_finishes_after_answering_says_so_on_standard_error() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route("GET", &path(), 200, &opened("owner"));
    api.route("DELETE", &path(), 202, &deleted(false));
    let ran = home.sharing(&["delete", FLARE, "--yes", "--json"]);
    ran.assert_ok();
    let document: Value = serde_json::from_str(&ran.stdout).unwrap();
    assert_eq!(document["data"]["finished"], json!(false), "{}", ran.all());
    assert!(
        ran.stderr.contains("The server goes on deleting the share"),
        "{}",
        ran.all()
    );
}

#[test]
fn a_missing_share_is_refused_with_the_servers_code_and_nothing_is_deleted() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "GET",
        &path(),
        404,
        &problem("flare::shares::not_found", 404, &api.origin),
    );
    home.sharing(&["delete", FLARE, "--yes"])
        .assert_failed("flare::shares::not_found");
    assert!(api.requests_to(&path()).iter().all(|r| r.method == "GET"));
}
