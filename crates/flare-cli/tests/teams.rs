//! `flare teams`, `flare grant --everyone`, `flare revoke`, `flare grants`,
//! `flare shares --everyone` and `flare requests` against a fake share API:
//! what each sends and what it prints.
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

fn logged_in(api: &FakeApi) -> Home {
    let home = Home::new();
    api.issue();
    home.sharing(&["login", &api.origin]).assert_ok();
    home
}

fn team(members: u32) -> Value {
    json!({
        "name": "design",
        "owner": "ana@example.org",
        "managed_by": "flare",
        "role": "owner",
        "members": members,
        "created": "2026-11-23T10:00:00Z",
    })
}

#[test]
fn teams_create_posts_the_name_and_prints_the_team() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route("POST", "/api/teams", 201, &team(1));
    let ran = home.sharing(&["teams", "create", "design", "--json"]);
    ran.assert_ok();
    assert!(ran.stdout.contains("design"), "{}", ran.all());
    let sent = &api.requests_to("/api/teams")[0];
    assert_eq!(sent.json(), json!({"name": "design"}));
}

#[test]
fn teams_create_keeps_the_servers_code_for_a_taken_name() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "POST",
        "/api/teams",
        409,
        &problem("flare::teams::name_taken", 409, &api.origin),
    );
    home.sharing(&["teams", "create", "design"])
        .assert_failed("flare::teams::name_taken");
}

#[test]
fn teams_add_and_remove_send_each_person_to_the_members_route() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    let changed = json!({"team": team(2), "changed": ["jo@example.org"]});
    api.route("POST", "/api/teams/design/members", 200, &changed);
    api.route("DELETE", "/api/teams/design/members", 200, &changed);
    home.sharing(&["teams", "add", "design", "--with", "jo@example.org"])
        .assert_ok();
    home.sharing(&[
        "teams",
        "remove",
        "design",
        "--with",
        "jo@example.org",
        "--yes",
    ])
    .assert_ok();
    let sent = api.requests_to("/api/teams/design/members");
    assert_eq!(sent[0].method, "POST");
    assert_eq!(sent[1].method, "DELETE");
    assert_eq!(sent[1].json(), json!({"with": ["jo@example.org"]}));
}

#[test]
fn teams_list_and_show_print_the_teams_and_the_members() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route("GET", "/api/teams", 200, &json!({"items": [team(2)]}));
    api.route(
        "GET",
        "/api/teams/design",
        200,
        &json!({"team": team(2), "members": ["ana@example.org", "jo@example.org"]}),
    );
    let listed = home.sharing(&["teams", "list"]);
    listed.assert_ok();
    assert!(listed.stdout.contains("design"), "{}", listed.all());
    let shown = home.sharing(&["teams", "show", "design"]);
    assert!(shown.stdout.contains("design"), "{}", shown.all());
    shown.assert_ok();
    assert!(shown.stdout.contains("jo@example.org"), "{}", shown.all());
}

#[test]
fn teams_show_prints_every_team_it_finds_in_the_order_of_the_names_and_names_each_that_failed() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    // Each route answers one call, and the command runs twice.
    for _ in 0..2 {
        api.route(
            "GET",
            "/api/teams/design",
            200,
            &json!({"team": team(2), "members": ["ana@example.org", "jo@example.org"]}),
        );
        api.route(
            "GET",
            "/api/teams/missing",
            404,
            &problem("flare::teams::not_found", 404, &api.origin),
        );
    }
    let ran = home.sharing(&["teams", "show", "missing", "design", "--json"]);
    assert_eq!(ran.code, Some(1), "{}", ran.all());
    let printed: Value = serde_json::from_str(&ran.stdout).unwrap();
    assert_eq!(
        printed["data"],
        json!([{"team": "design", "members": [
            {"member": "ana@example.org", "role": "owner"},
            {"member": "jo@example.org", "role": "member"},
        ]}]),
        "{printed}"
    );
    let failures = printed["failures"].as_array().unwrap();
    assert_eq!(failures.len(), 1, "{printed}");
    assert_eq!(failures[0]["key"], "missing", "{printed}");
    assert_eq!(failures[0]["code"], "flare::teams::not_found", "{printed}");
    let text = home.sharing(&["teams", "show", "missing", "design"]);
    assert_eq!(text.code, Some(1), "{}", text.all());
    assert!(
        text.stdout.contains("jo@example.org  member"),
        "{}",
        text.all()
    );
    assert!(text.stderr.contains("missing"), "{}", text.all());
}

#[test]
fn teams_delete_repeats_until_the_server_finishes_and_says_the_name_is_free() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    let part = json!({"team": "design", "finished": false, "grants_removed": 200});
    let last = json!({"team": "design", "finished": true, "grants_removed": 3});
    api.route("DELETE", "/api/teams/design", 200, &part);
    api.route("DELETE", "/api/teams/design", 200, &last);
    let ran = home.sharing(&["teams", "delete", "design", "--yes"]);
    ran.assert_ok();
    assert_eq!(api.requests_to("/api/teams/design").len(), 2);
    let text = ran.all();
    assert!(text.contains("removed its grant from 203 flares"), "{text}");
    assert!(text.contains("name design is free"), "{text}");
    api.route("DELETE", "/api/teams/design", 200, &last);
    let json = home.sharing(&["teams", "delete", "design", "--yes", "--json"]);
    json.assert_ok();
    let printed: Value = serde_json::from_str(&json.stdout).unwrap();
    assert_eq!(
        printed["data"],
        json!([{"team": "design", "finished": true, "grants_removed": 3}]),
        "{}",
        json.all()
    );
}

#[test]
fn a_team_name_from_the_server_prints_its_control_characters_escaped_and_stays_exact_in_json() {
    let name = "design\nnorth\u{1b}\u{202e}";
    for finished in [true, false] {
        let api = FakeApi::start();
        let home = logged_in(&api);
        let calls = if finished { 1 } else { 1_000 };
        let answer = json!({"team": name, "finished": finished, "grants_removed": 0});
        let delete = |extra: &[&str]| {
            for _ in 0..calls {
                api.route("DELETE", "/api/teams/design", 200, &answer);
            }
            let ran = home.sharing(&[&["teams", "delete", "design", "--yes"], extra].concat());
            ran.assert_ok();
            ran
        };
        let text = delete(&[]).all();
        assert!(!text.contains(['\u{1b}', '\u{202e}']), "{text:?}");
        assert!(!text.contains("design\n"), "{text:?}");
        assert!(
            text.contains(r"The team design\nnorth\u{1b}\u{202e} "),
            "{text:?}"
        );
        let json = delete(&["--json"]);
        let printed: Value = serde_json::from_str(&json.stdout).unwrap();
        assert_eq!(printed["data"][0]["team"], name, "{}", json.all());
        if !finished {
            assert!(text.contains("flare teams delete design --yes"), "{text:?}");
        }
    }
}

#[test]
fn teams_transfer_puts_the_new_owner_and_prints_the_team() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    let moved = json!({
        "name": "design",
        "owner": "jo@example.org",
        "managed_by": "flare",
        "role": "member",
        "members": 2,
        "created": "2026-11-24T09:00:00Z"
    });
    api.route("PUT", "/api/teams/design/owner", 200, &moved);
    let ran = home.sharing(&[
        "teams",
        "transfer",
        "design",
        "--to",
        "jo@example.org",
        "--yes",
        "--json",
    ]);
    ran.assert_ok();
    let sent = api.requests_to("/api/teams/design/owner");
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].json(), json!({"to": "jo@example.org"}));
    let printed: Value = serde_json::from_str(&ran.stdout).unwrap();
    assert_eq!(printed["data"]["owner"], "jo@example.org", "{}", ran.all());
    assert_eq!(printed["data"]["role"], "member");
}

#[test]
fn teams_transfer_to_someone_outside_the_team_names_teams_add() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "PUT",
        "/api/teams/design/owner",
        409,
        &problem("flare::teams::not_a_member", 409, &api.origin),
    );
    let ran = home.sharing(&[
        "teams",
        "transfer",
        "design",
        "--to",
        "jo@example.org",
        "--yes",
    ]);
    assert_ne!(ran.code, Some(0), "{}", ran.all());
    let text = ran.all();
    assert!(text.contains("flare::teams::not_a_member"), "{text}");
    assert!(text.contains("flare teams add"), "{text}");
}

#[test]
fn teams_delete_without_yes_and_without_input_asks_and_sends_nothing() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    let ran = home.sharing(&["teams", "delete", "design", "--no-input"]);
    assert_ne!(ran.code, Some(0), "{}", ran.all());
    assert!(api.requests_to("/api/teams/design").is_empty());
}

#[test]
fn revoke_and_teams_remove_without_yes_and_without_input_send_nothing() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    let ran = home.sharing(&["revoke", FLARE, "--with", "everyone", "--no-input"]);
    assert_ne!(ran.code, Some(0), "{}", ran.all());
    let ran = home.sharing(&[
        "teams",
        "remove",
        "design",
        "--with",
        "jo@example.org",
        "--no-input",
    ]);
    assert_ne!(ran.code, Some(0), "{}", ran.all());
    assert!(api.requests_to(&format!("/api/grants/{FLARE}")).is_empty());
    assert!(api.requests_to("/api/teams/design/members").is_empty());
}

#[test]
fn grant_with_everyone_sends_everyone_in_with_beside_a_team() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "POST",
        &format!("/api/grants/{FLARE}"),
        200,
        &json!({
            "share": {
                "id": FLARE, "title": "Plans", "format": "markdown",
                "owner": "ana@example.org", "role": "owner", "version": 1,
                "created": "2026-11-23T10:00:00Z",
            },
            "granted": ["team:design", "everyone"],
            "responds_to": [],
        }),
    );
    home.sharing(&["grant", FLARE, "--with", "team:design,everyone"])
        .assert_ok();
    let sent = &api.requests_to(&format!("/api/grants/{FLARE}"))[0];
    assert_eq!(
        sent.json(),
        json!({"with": ["team:design", "everyone"], "re": []})
    );
}

#[test]
fn grant_and_revoke_refuse_an_everyone_flag_before_any_request() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    let granted = home.sharing(&["grant", FLARE, "--everyone"]);
    assert_eq!(granted.code, Some(2), "{}", granted.all());
    let revoked = home.sharing(&["revoke", FLARE, "--everyone", "--yes"]);
    assert_eq!(revoked.code, Some(2), "{}", revoked.all());
    assert!(api.requests_to(&format!("/api/grants/{FLARE}")).is_empty());
}

#[test]
fn revoke_sends_people_teams_and_everyone_to_the_grants_route() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    let path = format!("/api/grants/{FLARE}");
    api.route(
        "DELETE",
        &path,
        200,
        &json!({"flare": FLARE, "revoked": ["jo@example.org", "everyone"]}),
    );
    let ran = home.sharing(&[
        "revoke",
        FLARE,
        "--with",
        "jo@example.org",
        "--with",
        "everyone",
        "--yes",
    ]);
    ran.assert_ok();
    assert!(ran.stdout.contains("everyone"), "{}", ran.all());
    let sent = &api.requests_to(&path)[0];
    assert_eq!(sent.method, "DELETE");
    assert_eq!(sent.json(), json!({"with": ["jo@example.org", "everyone"]}));
}

#[test]
fn revoke_with_nobody_named_is_refused_before_any_request_and_one_name_is_admitted() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    let refused = home.sharing(&["revoke", FLARE]);
    assert_ne!(refused.code, Some(0), "{}", refused.all());
    assert!(api.requests_to(&format!("/api/grants/{FLARE}")).is_empty());
    api.route(
        "DELETE",
        &format!("/api/grants/{FLARE}"),
        200,
        &json!({"flare": FLARE, "revoked": []}),
    );
    home.sharing(&["revoke", FLARE, "--with", "everyone", "--yes"])
        .assert_ok();
}

#[test]
fn grants_lists_people_teams_and_everyone_with_their_state() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "GET",
        &format!("/api/grants/{FLARE}"),
        200,
        &json!({"flare": FLARE, "items": [
            {"grantee": "jo@example.org", "kind": "person", "role": "reader", "state": "active",
             "granted_by": "ana@example.org", "created": "2026-11-23T10:00:00Z"},
            {"grantee": "team:design", "kind": "team", "role": "reader", "state": "dormant",
             "granted_by": "ana@example.org", "created": "2026-11-23T10:00:00Z"},
            {"grantee": "everyone", "kind": "everyone", "role": "reader", "state": "active",
             "granted_by": "ana@example.org", "created": "2026-11-23T10:00:00Z",
             "audience": "example.org"},
        ]}),
    );
    let ran = home.sharing(&["grants", FLARE]);
    ran.assert_ok();
    assert!(ran.stdout.contains("dormant"), "{}", ran.all());
    assert!(ran.stdout.contains("team:design"), "{}", ran.all());
    assert!(ran.stdout.contains("everyone"), "{}", ran.all());
}

#[test]
fn an_owners_grants_list_reads_any_everyone_choice_because_the_command_never_prints_it() {
    for everyone in [
        json!({"available": true, "audience": "example.org", "refusal": null}),
        json!({"kind": "available", "audience": "example.org"}),
        json!({"kind": "a-later-kind"}),
    ] {
        let api = FakeApi::start();
        let home = logged_in(&api);
        api.route(
            "GET",
            &format!("/api/grants/{FLARE}"),
            200,
            &json!({"flare": FLARE, "everyone": everyone, "items": [
                {"grantee": "jo@example.org", "kind": "person", "role": "reader",
                 "state": "active", "granted_by": "ana@example.org",
                 "created": "2026-11-23T10:00:00Z"},
            ]}),
        );
        let ran = home.sharing(&["grants", FLARE]);
        ran.assert_ok();
        assert!(ran.stdout.contains("jo@example.org"), "{}", ran.all());
    }
}

#[test]
fn shares_with_me_everyone_asks_for_the_shares_open_to_everyone_too() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "GET",
        "/api/shares",
        200,
        &json!({"items": [], "more": false}),
    );
    home.sharing(&["shares", "--with-me", "--everyone"])
        .assert_ok();
    let target = api.requests_to("/api/shares")[0].target.clone();
    assert!(
        target.starts_with("/api/shares?scope=with-me&limit="),
        "{target}"
    );
    assert!(target.ends_with("&everyone=true"), "{target}");
}

#[test]
fn a_missing_team_recovers_by_listing_teams_and_offers_asking_the_owner_as_the_alternative() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "GET",
        "/api/teams/design",
        404,
        &problem("flare::teams::not_found", 404, &api.origin),
    );
    let ran = home.sharing(&["teams", "show", "design", "--json"]);
    ran.assert_failed("flare::teams::not_found");
    let text = ran.all();
    assert!(
        text.contains(r#""recovery":{"kind":"run","call":"flare teams list"}"#),
        "{text}"
    );
    assert!(text.contains("ask the team's owner to add you"), "{text}");
}

fn directory_team() -> Value {
    json!({
        "name": "design",
        "managed_by": "directory",
        "role": "member",
        "members": 2,
    })
}

#[test]
fn teams_list_prints_a_directory_team_with_managed_by_and_no_owner() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "GET",
        "/api/teams",
        200,
        &json!({"items": [team(2), directory_team()]}),
    );
    let ran = home.sharing(&["teams", "list", "--json"]);
    ran.assert_ok();
    let printed: Value = serde_json::from_str(&ran.stdout).unwrap();
    let rows = printed["data"]["items"]
        .as_array()
        .unwrap_or_else(|| printed["data"].as_array().unwrap());
    let directory = rows
        .iter()
        .find(|row| row["name"] == "design" && row["managed_by"] == "directory");
    let directory = directory.unwrap_or_else(|| panic!("{}", ran.all()));
    assert!(
        directory.get("owner").is_none_or(Value::is_null),
        "{}",
        ran.all()
    );
    assert!(
        directory.get("created").is_none_or(Value::is_null),
        "{}",
        ran.all()
    );
    assert_eq!(directory["role"], "member");
    assert!(
        rows.iter()
            .any(|row| row["managed_by"] == "flare" && row["owner"] == "ana@example.org"),
        "{}",
        ran.all()
    );
}

#[test]
fn teams_list_says_in_text_that_the_directory_manages_a_team_with_no_owner() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "GET",
        "/api/teams",
        200,
        &json!({"items": [directory_team()]}),
    );
    let ran = home.sharing(&["teams", "list"]);
    ran.assert_ok();
    assert!(ran.stdout.contains("directory"), "{}", ran.all());
    assert!(
        ran.all().contains("managed by your directory"),
        "{}",
        ran.all()
    );
}

#[test]
fn teams_show_of_a_directory_team_names_every_member_a_member() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "GET",
        "/api/teams/design",
        200,
        &json!({"team": directory_team(), "members": ["ana@example.org", "jo@example.org"]}),
    );
    let ran = home.sharing(&["teams", "show", "design", "--json"]);
    ran.assert_ok();
    let printed: Value = serde_json::from_str(&ran.stdout).unwrap();
    let text = printed.to_string();
    assert!(!text.contains("\"owner\""), "{text}");
    assert!(text.contains("jo@example.org"), "{text}");
}

#[test]
fn a_change_to_teams_managed_elsewhere_names_the_directory_and_no_command() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "POST",
        "/api/teams/design/members",
        403,
        &problem("flare::teams::managed_elsewhere", 403, &api.origin),
    );
    let ran = home.sharing(&[
        "teams",
        "add",
        "design",
        "--with",
        "jo@example.org",
        "--json",
    ]);
    ran.assert_failed("flare::teams::managed_elsewhere");
    let text = ran.all();
    assert!(text.contains("directory"), "{text}");
    assert!(!text.contains(r#""kind":"run""#), "{text}");
}

/// Whether `word` is a compact age such as `3d`: digits, then one of the
/// units `s`, `m`, `h`, `d` or `w`. A test cannot fix the clock that
/// `flare requests` reads, so it checks the form of the age.
fn compact_age(word: &str) -> bool {
    word.split_at_checked(word.len().saturating_sub(1))
        .is_some_and(|(number, unit)| {
            !number.is_empty()
                && number.bytes().all(|byte| byte.is_ascii_digit())
                && ["s", "m", "h", "d", "w"].contains(&unit)
        })
}

/// An access request row as `GET /api/access-requests` sends it.
fn request_row(requester: &str, asked: &str) -> Value {
    json!({
        "requester": requester,
        "flare": FLARE,
        "title": "Release notes for 0.9",
        "asked": asked,
    })
}

#[test]
fn requests_lists_who_asked_newest_first_with_the_grant_command_under_each() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "GET",
        "/api/access-requests",
        200,
        &json!({"items": [
            request_row("sam@example.org", "2026-12-13T10:00:00Z"),
            request_row("lee@example.org", "2026-12-09T08:30:00Z"),
        ], "more": false}),
    );
    let ran = home.sharing(&["requests"]);
    ran.assert_ok();
    let text = ran.all();
    assert!(
        text.contains("2 live requests on flares you own, newest first."),
        "{text}"
    );
    let sam = ran.stdout.find("sam@example.org").expect("sam's row");
    let lee = ran.stdout.find("lee@example.org").expect("lee's row");
    assert!(sam < lee, "{text}");
    assert!(!ran.stdout.contains("Dec 2026"), "{text}");
    for line in ran
        .stdout
        .lines()
        .filter(|line| line.contains("@example.org  "))
    {
        let asked = line.split_whitespace().nth(1).unwrap_or_default();
        assert!(compact_age(asked), "{line}");
    }
    assert!(ran.stdout.contains("Release notes for 0.9"), "{text}");
    assert!(
        ran.stdout
            .contains(&format!("\n  flare grant {FLARE} --with sam@example.org")),
        "{text}"
    );
}

#[test]
fn requests_prints_the_count_line_a_blank_line_and_how_long_ago_each_was_asked() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "GET",
        "/api/access-requests",
        200,
        &json!({"items": [request_row("sam@example.org", "2026-12-13T10:00:00Z")], "more": false}),
    );
    let ran = home.sharing(&["requests"]);
    ran.assert_ok();
    let lines: Vec<&str> = ran.stdout.lines().collect();
    assert_eq!(
        lines[0], "1 live request on flares you own.",
        "{}",
        ran.stdout
    );
    assert_eq!(lines[1], "", "{}", ran.stdout);
    // flare's other list commands print a header row, so this one keeps it.
    assert!(lines[2].starts_with("REQUESTER"), "{}", ran.stdout);
    assert!(lines[3].starts_with("sam@example.org"), "{}", ran.stdout);
    assert!(lines[2].contains("  ASKED  "), "{}", ran.stdout);
    let asked = lines[3].split_whitespace().nth(1).unwrap_or_default();
    assert!(compact_age(asked), "{}", ran.stdout);
    assert_eq!(
        lines[4],
        format!("  flare grant {FLARE} --with sam@example.org"),
        "{}",
        ran.stdout
    );
}

#[test]
fn requests_quotes_an_address_that_a_shell_would_read_as_more_than_one_word() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    let requester = "a`>pwned`|x@x.example";
    let row = request_row(requester, "2026-12-13T10:00:00Z");
    api.route(
        "GET",
        "/api/access-requests",
        200,
        &json!({"items": [row.clone()], "more": false}),
    );
    api.route(
        "GET",
        "/api/access-requests",
        200,
        &json!({"items": [row], "more": false}),
    );
    let quoted = format!("flare grant {FLARE} --with 'a`>pwned`|x@x.example'");
    let ran = home.sharing(&["requests"]);
    ran.assert_ok();
    assert!(
        ran.stdout.contains(&format!("\n  {quoted}\n")),
        "{}",
        ran.stdout
    );
    let ran = home.sharing(&["requests", "--json"]);
    ran.assert_ok();
    let document: Value = serde_json::from_str(&ran.stdout).unwrap();
    assert_eq!(document["data"][0]["grant"], quoted.as_str(), "{document}");
}

#[test]
fn requests_refuses_an_answer_whose_requester_is_not_one_person() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    for requester in ["everyone,a@corp.example", "everyone"] {
        api.route(
            "GET",
            "/api/access-requests",
            200,
            &json!({"items": [
                request_row("sam@example.org", "2026-12-13T10:00:00Z"),
                request_row(requester, "2026-12-13T09:00:00Z"),
            ], "more": false}),
        );
        let ran = home.sharing(&["requests"]);
        ran.assert_failed("flare::network::bad_answer");
        assert!(ran.all().contains(requester), "{}", ran.all());
        assert!(!ran.all().contains("flare grant"), "{}", ran.all());
    }
}

#[test]
fn requests_as_json_gives_the_grant_command_and_with_long_the_share_and_the_time() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "GET",
        "/api/access-requests",
        200,
        &json!({"items": [request_row("sam@example.org", "2026-12-13T10:00:00Z")], "more": false}),
    );
    api.route(
        "GET",
        "/api/access-requests",
        200,
        &json!({"items": [request_row("sam@example.org", "2026-12-13T10:00:00Z")], "more": false}),
    );
    let grant = format!("flare grant {FLARE} --with sam@example.org");
    let ran = home.sharing(&["requests", "--json"]);
    ran.assert_ok();
    let document: Value = serde_json::from_str(&ran.stdout).unwrap();
    let row = &document["data"][0];
    assert_eq!(row["requester"], "sam@example.org", "{document}");
    assert_eq!(row["grant"], grant.as_str());
    assert_eq!(row["asked"], "2026-12-13T10:00:00.000Z", "{document}");
    assert!(row.get("day").is_none(), "{document}");
    assert_eq!(document["summary"], json!({"count": 1, "more": false}));
    let ran = home.sharing(&["requests", "--json", "--long"]);
    ran.assert_ok();
    let document: Value = serde_json::from_str(&ran.stdout).unwrap();
    let row = &document["data"][0];
    assert_eq!(row["flare"], FLARE, "{document}");
}

#[test]
fn requests_past_the_hundred_shown_says_that_older_ones_are_left_out() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    let items: Vec<Value> = (0..100)
        .map(|n| request_row(&format!("p{n}@example.org"), "2026-12-13T10:00:00Z"))
        .collect();
    api.route(
        "GET",
        "/api/access-requests",
        200,
        &json!({"items": items, "more": true}),
    );
    let ran = home.sharing(&["requests"]);
    ran.assert_ok();
    let text = ran.all();
    assert!(
        text.contains("The 100 newest live requests on flares you own. Older ones are not shown."),
        "{text}"
    );
}

#[test]
fn requests_with_none_live_says_so() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "GET",
        "/api/access-requests",
        200,
        &json!({"items": [], "more": false}),
    );
    let ran = home.sharing(&["requests"]);
    ran.assert_ok();
    assert!(
        ran.all().contains("No live requests on flares you own."),
        "{}",
        ran.all()
    );
}

/// The server's answer of `count` access requests, with `more` saying
/// whether older live ones exist past them.
fn requests_page(count: usize, more: bool) -> Value {
    let items: Vec<Value> = (0..count)
        .map(|index| request_row(&format!("p{index}@example.org"), "2026-12-13T10:00:00Z"))
        .collect();
    json!({"items": items, "more": more})
}

#[test]
fn requests_json_says_truncated_when_the_server_has_more() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "GET",
        "/api/access-requests",
        200,
        &requests_page(100, true),
    );
    let ran = home.sharing(&["requests", "--json"]);
    ran.assert_ok();
    let printed: Value = serde_json::from_str(&ran.stdout).unwrap();
    assert_eq!(printed["truncated"], true, "{printed}");
    assert!(printed.get("total").is_none(), "{printed}");
    assert_eq!(printed["summary"]["more"], true, "{printed}");
    assert_eq!(printed["data"].as_array().unwrap().len(), 100);
}

#[test]
fn requests_json_counts_every_request_when_the_server_has_no_more() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "GET",
        "/api/access-requests",
        200,
        &requests_page(100, false),
    );
    let ran = home.sharing(&["requests", "--json"]);
    ran.assert_ok();
    let printed: Value = serde_json::from_str(&ran.stdout).unwrap();
    assert_eq!(printed["truncated"], false, "{printed}");
    assert_eq!(printed["total"], 100, "{printed}");
    assert_eq!(printed["summary"]["more"], false, "{printed}");
}

#[test]
fn a_malformed_team_name_is_refused_naming_it_with_exit_2() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    let before = api.requests().len();
    for args in [
        &["teams", "create", "Design"][..],
        &["teams", "add", "a/b", "--with", "jo@example.org"],
        &[
            "teams",
            "remove",
            "a b",
            "--with",
            "jo@example.org",
            "--yes",
        ],
        &["teams", "show", "design", "UPPER"],
        &[
            "teams",
            "transfer",
            "x_y",
            "--to",
            "jo@example.org",
            "--yes",
        ],
        &["teams", "delete", "", "--yes"],
    ] {
        home.sharing(args).assert_refused_naming("<NAME>");
    }
    assert_eq!(api.requests().len(), before);
    // The twin: a well-formed name reaches the server in the path.
    api.route(
        "GET",
        "/api/teams/design-2",
        200,
        &json!({"team": team(1), "members": ["ana@example.org"]}),
    );
    home.sharing(&["teams", "show", "design-2"]).assert_ok();
    assert_eq!(api.requests_to("/api/teams/design-2").len(), 1);
}
