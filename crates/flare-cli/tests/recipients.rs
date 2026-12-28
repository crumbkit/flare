//! `flare recipients list` and `flare recipients forget` against a fake
//! share API: what each sends and what it prints.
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

use api::{FakeApi, Fakes as _, problem};
use run::Home;
use serde_json::{Value, json};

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

/// The fake answer to a list of past recipients, from a server
/// that keeps `kept` of them. It answers at most 20, as the server does.
fn people(kept: usize) -> Value {
    let items: Vec<Value> = (0..kept.min(20))
        .map(|number| {
            json!({
                "person": format!("person{number}@example.org"),
                "last_shared": "2026-12-10T09:00:00Z",
                "shares": 1,
            })
        })
        .collect();
    json!({ "items": items })
}

/// The JSON document that `flare recipients list` with `flags` prints
/// against a server that keeps `kept` people, and the footer that the same
/// call prints as text.
fn listed(kept: usize, flags: &[&str]) -> (Value, String) {
    let api = FakeApi::start();
    let home = logged_in(&api);
    let mut args = vec!["recipients", "list"];
    args.extend_from_slice(flags);
    api.route("GET", "/api/recipients", 200, &people(kept));
    let text = home.sharing(&args);
    text.assert_ok();
    args.push("--json");
    api.route("GET", "/api/recipients", 200, &people(kept));
    let ran = home.sharing(&args);
    ran.assert_ok();
    // A smaller limit would hide from the command how many people there are.
    for sent in api.requests_to("/api/recipients") {
        assert!(sent.target.ends_with("limit=20"), "{}", sent.target);
    }
    (serde_json::from_str(&ran.stdout).unwrap(), text.stderr)
}

#[test]
fn recipients_list_gives_no_total_when_the_server_listed_as_many_as_it_can() {
    for flags in [&[][..], &["--all"], &["--limit", "20"]] {
        let (printed, footer) = listed(50, flags);
        assert_eq!(printed["data"].as_array().unwrap().len(), 20);
        assert!(printed.get("total").is_none(), "{flags:?}: {printed}");
        assert_eq!(printed["truncated"], true, "{flags:?}: {printed}");
        assert_eq!(
            footer,
            "20 past recipients, and more match\nThe server returned its maximum of 20; there may be more past recipients, but this command cannot tell.\n"
        );
    }
}

#[test]
fn recipients_list_with_a_limit_gives_the_twenty_it_read_as_a_lower_bound() {
    for (limit, rows) in [("5", 5), ("19", 19)] {
        let (printed, footer) = listed(50, &["--limit", limit]);
        assert_eq!(printed["data"].as_array().unwrap().len(), rows);
        assert!(printed.get("total").is_none(), "{limit}: {printed}");
        assert_eq!(printed["truncated"], true, "{limit}: {printed}");
        let start = format!(
            "{limit} of at least 20 past recipients; `flare recipients list --all` prints 20 of them\n"
        );
        assert!(footer.starts_with(&start), "{footer}");
        assert!(
            footer.ends_with("but this command cannot tell.\n"),
            "{footer}"
        );
    }
}

#[test]
fn recipients_list_gives_the_total_when_the_server_listed_everyone() {
    let (printed, footer) = listed(12, &["--limit", "5"]);
    assert_eq!(printed["data"].as_array().unwrap().len(), 5);
    assert_eq!(printed["total"], 12, "{printed}");
    assert_eq!(printed["truncated"], true, "{printed}");
    assert!(
        footer.starts_with(
            "5 of 12 past recipients; `flare recipients list --all` prints every one\n"
        ),
        "{footer}"
    );
    for (kept, flags) in [(19, &[][..]), (12, &["--all"]), (5, &["--limit", "5"])] {
        let (printed, footer) = listed(kept, flags);
        assert_eq!(printed["total"], kept, "{printed}");
        assert_eq!(printed["truncated"], false, "{printed}");
        assert_eq!(footer, "");
    }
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
