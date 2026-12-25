//! The text that `flare grants`, `flare teams list`, `flare shares`,
//! `flare show` and `flare activity` print, byte for byte, against a fake
//! share API. Their documents hold typed values, and the text names each
//! value as the share API spells it.
#![cfg(test)]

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

use api::{FLARE, FakeApi, Fakes as _};
use run::Home;
use serde_json::json;

fn logged_in(api: &FakeApi) -> Home {
    let home = Home::new();
    api.issue();
    home.sharing(&["login", &api.origin]).assert_ok();
    home
}

/// Runs `args` and checks that standard output is `expected`.
fn prints(home: &Home, args: &[&str], expected: &str) {
    let ran = home.sharing(args);
    ran.assert_ok();
    assert_eq!(ran.stdout, expected, "{args:?}:\n{}", ran.all());
}

const GRANTS: &str = "GRANTEE         KIND      ROLE    STATE\nteam:design     team      reader  dormant\njo@example.org  person    admin   active\neveryone        everyone  reader  active\n";
const TEAMS: &str = "NAME    OWNER            MANAGED_BY  ROLE    MEMBERS\ndesign  ana@example.org  flare       owner   3\nstaff   -                directory   member  40\n";
const SHARES: &str = "ID                                TITLE  OWNER            ROLE    VERSION  CREATED\n0123456789abcdef0123456789abcdef  Plan   ana@example.org  owner   2        2026-11-23T10:00:00Z\n1123456789abcdef0123456789abcdef  Plan   ana@example.org  admin   2        2026-11-23T10:00:00Z\n2123456789abcdef0123456789abcdef  Plan   ana@example.org  reader  2        2026-11-23T10:00:00Z\n";
const SHOW_MARKDOWN: &str = "ID                                TITLE  OWNER            ROLE    VERSION  LATEST  FORMAT\n3f9c0a17e2b44d6f8a1c5b7e9d20f4a6  Plan   ana@example.org  reader  2        3       markdown\n  # Plan\n  \n  Ship it.\n";
const SHOW_HTML: &str = "ID                                TITLE  OWNER            ROLE   VERSION  LATEST  FORMAT\n3f9c0a17e2b44d6f8a1c5b7e9d20f4a6  Plan   ana@example.org  admin  2        3       html\n  An HTML share: the reading page shows its file in a sandboxed frame.\n";
const ACTIVITY: &str = "FLARE                             KIND      RESPONSE                          TITLE   COMMENT                           PARENT                            BY               VERSION  BODY       AT                    ALSO\n3f9c0a17e2b44d6f8a1c5b7e9d20f4a6  response  0123456789abcdef0123456789abcdec  Answer  -                                 -                                 jo@example.org   1        -          2026-11-23T10:00:00Z  []\n3f9c0a17e2b44d6f8a1c5b7e9d20f4a6  comment   -                                 -       0123456789abcdef0123456789abcdee  -                                 jo@example.org   -        A comment  2026-11-23T11:00:00Z  []\n3f9c0a17e2b44d6f8a1c5b7e9d20f4a6  reply     -                                 -       0123456789abcdef0123456789abcded  0123456789abcdef0123456789abcdee  ana@example.org  -        A reply    2026-11-23T12:00:00Z  []\n3f9c0a17e2b44d6f8a1c5b7e9d20f4a6  edited    -                                 -       0123456789abcdef0123456789abcdee  -                                 jo@example.org   -        An edit    2026-11-23T13:00:00Z  []\n3f9c0a17e2b44d6f8a1c5b7e9d20f4a6  deleted   -                                 -       0123456789abcdef0123456789abcded  0123456789abcdef0123456789abcdee  ana@example.org  -        -          2026-11-23T14:00:00Z  []\n";

#[test]
fn the_text_of_flare_grants_is_unchanged() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "GET",
        &format!("/api/grants/{FLARE}"),
        200,
        &json!({"flare": FLARE, "items": [
            {"grantee": "jo@example.org", "kind": "person", "role": "admin", "state": "active",
             "granted_by": "ana@example.org", "created": "2026-11-23T10:00:00Z"},
            {"grantee": "team:design", "kind": "team", "role": "reader", "state": "dormant",
             "granted_by": "ana@example.org", "created": "2026-11-23T10:00:00Z"},
            {"grantee": "everyone", "kind": "everyone", "role": "reader", "state": "active",
             "granted_by": "ana@example.org", "created": "2026-11-23T10:00:00Z",
             "audience": "example.org"},
        ]}),
    );
    prints(&home, &["grants", FLARE], GRANTS);
}

#[test]
fn the_text_of_flare_teams_list_and_flare_shares_is_unchanged() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route(
        "GET",
        "/api/teams",
        200,
        &json!({"items": [
            {"name": "design", "owner": "ana@example.org", "managed_by": "flare", "role": "owner",
             "members": 3, "created": "2026-11-23T10:00:00Z"},
            {"name": "staff", "managed_by": "directory", "role": "member", "members": 40},
        ]}),
    );
    prints(&home, &["teams", "list"], TEAMS);
    let share = |id: &str, role: &str| {
        json!({"id": id, "title": "Plan", "format": "markdown", "owner": "ana@example.org",
               "role": role, "version": 2, "created": "2026-11-23T10:00:00Z"})
    };
    api.route(
        "GET",
        "/api/shares",
        200,
        &json!({"items": [
            share("0123456789abcdef0123456789abcdef", "owner"),
            share("1123456789abcdef0123456789abcdef", "admin"),
            share("2123456789abcdef0123456789abcdef", "reader"),
        ], "more": false}),
    );
    prints(&home, &["shares"], SHARES);
}

#[test]
fn the_text_of_flare_show_is_unchanged_for_markdown_and_html() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    let opened = |format: &str, role: &str, content: &str| {
        json!({"share": {"id": FLARE, "title": "Plan", "format": format, "owner": "ana@example.org",
                         "role": role, "version": 3, "created": "2026-11-23T10:00:00Z"},
               "version": 2, "content": content})
    };
    let target = format!("/api/shares/{FLARE}");
    api.route(
        "GET",
        &target,
        200,
        &opened("markdown", "reader", "# Plan\n\nShip it.\n"),
    );
    prints(&home, &["show", FLARE], SHOW_MARKDOWN);
    api.route("GET", &target, 200, &opened("html", "admin", ""));
    prints(&home, &["show", FLARE], SHOW_HTML);
}

#[test]
fn the_text_of_flare_activity_is_unchanged() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    let comment = "0123456789abcdef0123456789abcdee";
    let reply = "0123456789abcdef0123456789abcded";
    let response = "0123456789abcdef0123456789abcdec";
    api.route(
        "GET",
        "/api/activity",
        200,
        &json!({"items": [
            {"kind": "response", "flare": FLARE, "response": response, "title": "Answer",
             "format": "markdown", "owner": "jo@example.org", "version": 1, "at": "2026-11-23T10:00:00Z", "also": []},
            {"kind": "comment", "flare": FLARE, "comment": comment, "by": "jo@example.org",
             "body": "A comment", "at": "2026-11-23T11:00:00Z"},
            {"kind": "reply", "flare": FLARE, "comment": reply, "parent": comment,
             "by": "ana@example.org", "body": "A reply", "at": "2026-11-23T12:00:00Z"},
            {"kind": "edited", "flare": FLARE, "comment": comment, "by": "jo@example.org",
             "body": "An edit", "at": "2026-11-23T13:00:00Z"},
            {"kind": "deleted", "flare": FLARE, "comment": reply, "parent": comment,
             "by": "ana@example.org", "at": "2026-11-23T14:00:00Z"},
        ], "cursor": "fc1.AAAAAAAAAAU", "more": false}),
    );
    prints(&home, &["activity", FLARE], ACTIVITY);
}
