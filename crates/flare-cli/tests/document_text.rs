//! The text that `flare grants`, `flare teams list`, `flare shares`,
//! `flare show`, `flare activity`, `flare share`, `flare grant`,
//! `flare revoke`, `flare teams add` and `flare teams remove` print, byte
//! for byte, against a fake share API, and the `--json` output of the same
//! runs. Their documents hold typed values, and the text and the JSON name each value as the
//! share API spells it.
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
const ACTIVITY: &str = "FLARE                             KIND      RESPONSE                          TITLE   COMMENT                           PARENT                            BY               VERSION  BODY       AT\n3f9c0a17e2b44d6f8a1c5b7e9d20f4a6  response  0123456789abcdef0123456789abcdec  Answer  -                                 -                                 jo@example.org   1        -          2026-11-23T10:00:00Z\n3f9c0a17e2b44d6f8a1c5b7e9d20f4a6  comment   -                                 -       0123456789abcdef0123456789abcdee  -                                 jo@example.org   -        A comment  2026-11-23T11:00:00Z\n3f9c0a17e2b44d6f8a1c5b7e9d20f4a6  reply     -                                 -       0123456789abcdef0123456789abcded  0123456789abcdef0123456789abcdee  ana@example.org  -        A reply    2026-11-23T12:00:00Z\n3f9c0a17e2b44d6f8a1c5b7e9d20f4a6  edited    -                                 -       0123456789abcdef0123456789abcdee  -                                 jo@example.org   -        An edit    2026-11-23T13:00:00Z\n3f9c0a17e2b44d6f8a1c5b7e9d20f4a6  deleted   -                                 -       0123456789abcdef0123456789abcded  0123456789abcdef0123456789abcdee  ana@example.org  -        -          2026-11-23T14:00:00Z\n";

// The --json output of the same runs, as flare printed it before its
// documents held typed values.
const GRANTS_JSON: &str = "{\"schema\":\"flare/grants/v1\",\"data\":[{\"grantee\":\"team:design\",\"kind\":\"team\",\"role\":\"reader\",\"state\":\"dormant\"},{\"grantee\":\"jo@example.org\",\"kind\":\"person\",\"role\":\"admin\",\"state\":\"active\"},{\"grantee\":\"everyone\",\"kind\":\"everyone\",\"role\":\"reader\",\"state\":\"active\"}],\"total\":3,\"truncated\":false}\n";
const TEAMS_JSON: &str = "{\"schema\":\"flare/teams-list/v1\",\"data\":[{\"name\":\"design\",\"owner\":\"ana@example.org\",\"managed_by\":\"flare\",\"role\":\"owner\",\"members\":3},{\"name\":\"staff\",\"owner\":null,\"managed_by\":\"directory\",\"role\":\"member\",\"members\":40}],\"total\":2,\"truncated\":false}\n";
const SHARES_JSON: &str = "{\"schema\":\"flare/shares/v1\",\"data\":[{\"id\":\"0123456789abcdef0123456789abcdef\",\"title\":\"Plan\",\"owner\":\"ana@example.org\",\"role\":\"owner\",\"version\":2,\"created\":\"2026-11-23T10:00:00Z\"},{\"id\":\"1123456789abcdef0123456789abcdef\",\"title\":\"Plan\",\"owner\":\"ana@example.org\",\"role\":\"admin\",\"version\":2,\"created\":\"2026-11-23T10:00:00Z\"},{\"id\":\"2123456789abcdef0123456789abcdef\",\"title\":\"Plan\",\"owner\":\"ana@example.org\",\"role\":\"reader\",\"version\":2,\"created\":\"2026-11-23T10:00:00Z\"}],\"truncated\":false,\"summary\":{\"cursor\":null}}\n";
const SHOW_MARKDOWN_JSON: &str = "{\"schema\":\"flare/show/v1\",\"data\":{\"id\":\"3f9c0a17e2b44d6f8a1c5b7e9d20f4a6\",\"title\":\"Plan\",\"owner\":\"ana@example.org\",\"role\":\"reader\",\"version\":2,\"latest\":3,\"format\":\"markdown\",\"content\":\"# Plan\\n\\nShip it.\\n\"}}\n";
const SHOW_HTML_JSON: &str = "{\"schema\":\"flare/show/v1\",\"data\":{\"id\":\"3f9c0a17e2b44d6f8a1c5b7e9d20f4a6\",\"title\":\"Plan\",\"owner\":\"ana@example.org\",\"role\":\"admin\",\"version\":2,\"latest\":3,\"format\":\"html\",\"content\":\"\"}}\n";
const ACTIVITY_JSON: &str = "{\"schema\":\"flare/activity/v1\",\"data\":[{\"flare\":\"3f9c0a17e2b44d6f8a1c5b7e9d20f4a6\",\"kind\":\"response\",\"response\":\"0123456789abcdef0123456789abcdec\",\"title\":\"Answer\",\"comment\":null,\"parent\":null,\"by\":\"jo@example.org\",\"version\":1,\"body\":null,\"at\":\"2026-11-23T10:00:00Z\",\"also\":[]},{\"flare\":\"3f9c0a17e2b44d6f8a1c5b7e9d20f4a6\",\"kind\":\"comment\",\"response\":null,\"title\":null,\"comment\":\"0123456789abcdef0123456789abcdee\",\"parent\":null,\"by\":\"jo@example.org\",\"version\":null,\"body\":\"A comment\",\"at\":\"2026-11-23T11:00:00Z\",\"also\":[]},{\"flare\":\"3f9c0a17e2b44d6f8a1c5b7e9d20f4a6\",\"kind\":\"reply\",\"response\":null,\"title\":null,\"comment\":\"0123456789abcdef0123456789abcded\",\"parent\":\"0123456789abcdef0123456789abcdee\",\"by\":\"ana@example.org\",\"version\":null,\"body\":\"A reply\",\"at\":\"2026-11-23T12:00:00Z\",\"also\":[]},{\"flare\":\"3f9c0a17e2b44d6f8a1c5b7e9d20f4a6\",\"kind\":\"edited\",\"response\":null,\"title\":null,\"comment\":\"0123456789abcdef0123456789abcdee\",\"parent\":null,\"by\":\"jo@example.org\",\"version\":null,\"body\":\"An edit\",\"at\":\"2026-11-23T13:00:00Z\",\"also\":[]},{\"flare\":\"3f9c0a17e2b44d6f8a1c5b7e9d20f4a6\",\"kind\":\"deleted\",\"response\":null,\"title\":null,\"comment\":\"0123456789abcdef0123456789abcded\",\"parent\":\"0123456789abcdef0123456789abcdee\",\"by\":\"ana@example.org\",\"version\":null,\"body\":null,\"at\":\"2026-11-23T14:00:00Z\",\"also\":[]}],\"truncated\":false,\"summary\":{\"cursor\":\"fc1.AAAAAAAAAAU\",\"more\":false},\"next\":[{\"text\":\"Read the activity that arrives after this.\",\"commands\":[{\"call\":\"flare activity 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6 --since fc1.AAAAAAAAAAU\"}]}]}\n";

#[test]
fn the_text_of_flare_grants_is_unchanged() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    // One answer for the text run and one for the --json run.
    for _ in 0..2 {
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
    }
    prints(&home, &["grants", FLARE], GRANTS);
    prints(&home, &["grants", FLARE, "--json"], GRANTS_JSON);
}

#[test]
fn the_text_of_flare_teams_list_and_flare_shares_is_unchanged() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    // One answer for the text run and one for the --json run.
    for _ in 0..2 {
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
    }
    prints(&home, &["teams", "list"], TEAMS);
    prints(&home, &["teams", "list", "--json"], TEAMS_JSON);
    let share = |id: &str, role: &str| {
        json!({"id": id, "title": "Plan", "format": "markdown", "owner": "ana@example.org",
               "role": role, "version": 2, "created": "2026-11-23T10:00:00Z"})
    };
    // One answer for the text run and one for the --json run.
    for _ in 0..2 {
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
    }
    prints(&home, &["shares"], SHARES);
    prints(&home, &["shares", "--json"], SHARES_JSON);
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
    // One answer for the text run and one for the --json run.
    for _ in 0..2 {
        api.route(
            "GET",
            &target,
            200,
            &opened("markdown", "reader", "# Plan\n\nShip it.\n"),
        );
    }
    prints(&home, &["show", FLARE], SHOW_MARKDOWN);
    prints(&home, &["show", FLARE, "--json"], SHOW_MARKDOWN_JSON);
    // One answer for the text run and one for the --json run.
    for _ in 0..2 {
        api.route("GET", &target, 200, &opened("html", "admin", ""));
    }
    prints(&home, &["show", FLARE], SHOW_HTML);
    prints(&home, &["show", FLARE, "--json"], SHOW_HTML_JSON);
}

#[test]
fn the_text_of_flare_activity_is_unchanged() {
    let api = FakeApi::start();
    let home = logged_in(&api);
    let comment = "0123456789abcdef0123456789abcdee";
    let reply = "0123456789abcdef0123456789abcded";
    let response = "0123456789abcdef0123456789abcdec";
    // One answer for the text run and one for the --json run.
    for _ in 0..2 {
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
    }
    prints(&home, &["activity", FLARE], ACTIVITY);
    prints(&home, &["activity", FLARE, "--json"], ACTIVITY_JSON);
}

/// The arguments of `flare revoke`, `flare teams add` and `flare teams
/// remove`, each naming jo, with the method and path of its request.
const CHANGES: [(&[&str], &str, &str); 3] = [
    (
        &["revoke", FLARE, "--with", "jo@example.org", "--yes"],
        "DELETE",
        "/api/grants/3f9c0a17e2b44d6f8a1c5b7e9d20f4a6",
    ),
    (
        &["teams", "add", "design", "--with", "jo@example.org"],
        "POST",
        "/api/teams/design/members",
    ),
    (
        &[
            "teams",
            "remove",
            "design",
            "--with",
            "jo@example.org",
            "--yes",
        ],
        "DELETE",
        "/api/teams/design/members",
    ),
];

/// Runs each command of [`CHANGES`] against a server that answers that it
/// changed `people`, and checks its text and its `--json` output.
fn changes_print(people: &[&str], expected: [(&str, &str); 3]) {
    for ((args, method, path), (text, document)) in CHANGES.into_iter().zip(expected) {
        let api = FakeApi::start();
        let home = logged_in(&api);
        let answer = if path.starts_with("/api/grants/") {
            json!({"flare": FLARE, "revoked": people})
        } else {
            json!({"team": {"name": "design", "owner": "ana@example.org", "managed_by": "flare",
                            "role": "owner", "members": 2, "created": "2026-11-23T10:00:00Z"},
                   "changed": people})
        };
        api.route(method, path, 200, &answer);
        prints(&home, args, text);
        api.route(method, path, 200, &answer);
        prints(&home, &[args, &["--json"]].concat(), document);
    }
}

#[test]
fn revoke_teams_add_and_teams_remove_print_none_when_they_change_nobody() {
    changes_print(
        &[],
        [
            (
                "FLARE                             REVOKED\n3f9c0a17e2b44d6f8a1c5b7e9d20f4a6  none\n",
                "{\"schema\":\"flare/revoke/v1\",\"data\":{\"flare\":\"3f9c0a17e2b44d6f8a1c5b7e9d20f4a6\",\"revoked\":[]}}\n",
            ),
            (
                "TEAM    MEMBERS  CHANGED\ndesign  2        none\n",
                "{\"schema\":\"flare/teams-add/v1\",\"data\":{\"team\":\"design\",\"members\":2,\"changed\":[]}}\n",
            ),
            (
                "TEAM    MEMBERS  CHANGED\ndesign  2        none\n",
                "{\"schema\":\"flare/teams-remove/v1\",\"data\":{\"team\":\"design\",\"members\":2,\"changed\":[]}}\n",
            ),
        ],
    );
}

#[test]
fn revoke_teams_add_and_teams_remove_print_the_addresses_they_changed() {
    changes_print(
        &["jo@example.org", "kim@example.org"],
        [
            (
                "FLARE                             REVOKED\n3f9c0a17e2b44d6f8a1c5b7e9d20f4a6  [\"jo@example.org\",\"kim@example.org\"]\n",
                "{\"schema\":\"flare/revoke/v1\",\"data\":{\"flare\":\"3f9c0a17e2b44d6f8a1c5b7e9d20f4a6\",\"revoked\":[\"jo@example.org\",\"kim@example.org\"]}}\n",
            ),
            (
                "TEAM    MEMBERS  CHANGED\ndesign  2        [\"jo@example.org\",\"kim@example.org\"]\n",
                "{\"schema\":\"flare/teams-add/v1\",\"data\":{\"team\":\"design\",\"members\":2,\"changed\":[\"jo@example.org\",\"kim@example.org\"]}}\n",
            ),
            (
                "TEAM    MEMBERS  CHANGED\ndesign  2        [\"jo@example.org\",\"kim@example.org\"]\n",
                "{\"schema\":\"flare/teams-remove/v1\",\"data\":{\"team\":\"design\",\"members\":2,\"changed\":[\"jo@example.org\",\"kim@example.org\"]}}\n",
            ),
        ],
    );
}

/// Runs `flare grant` against a server that answers that it granted the
/// flare to `people`, and checks its text and its `--json` output.
fn grant_prints(people: &[&str], text: &str, document: &str) {
    let api = FakeApi::start();
    let home = logged_in(&api);
    let args = ["grant", FLARE, "--with", "ana@example.org"];
    let answer = json!({
        "share": {"id": FLARE, "title": "Plan", "format": "markdown", "owner": "ana@example.org",
                  "role": "owner", "version": 2, "created": "2026-11-23T10:00:00Z"},
        "granted": people,
        "responds_to": [],
    });
    let path = format!("/api/grants/{FLARE}");
    api.route("POST", &path, 200, &answer);
    prints(&home, &args, text);
    api.route("POST", &path, 200, &answer);
    prints(&home, &[&args[..], &["--json"]].concat(), document);
}

#[test]
fn grant_prints_none_when_it_grants_nobody_and_the_addresses_otherwise() {
    grant_prints(
        &["jo@example.org"],
        "ID                                TITLE  VERSION  GRANTED\n3f9c0a17e2b44d6f8a1c5b7e9d20f4a6  Plan   2        [\"jo@example.org\"]\n",
        "{\"schema\":\"flare/grant/v1\",\"data\":{\"id\":\"3f9c0a17e2b44d6f8a1c5b7e9d20f4a6\",\"title\":\"Plan\",\"version\":2,\"granted\":[\"jo@example.org\"],\"responds_to\":[]}}\n",
    );
    grant_prints(
        &[],
        "ID                                TITLE  VERSION  GRANTED\n3f9c0a17e2b44d6f8a1c5b7e9d20f4a6  Plan   2        none\n",
        "{\"schema\":\"flare/grant/v1\",\"data\":{\"id\":\"3f9c0a17e2b44d6f8a1c5b7e9d20f4a6\",\"title\":\"Plan\",\"version\":2,\"granted\":[],\"responds_to\":[]}}\n",
    );
}

/// Runs `flare share review.md` with `options` against a server that
/// answers `answer` at `path`, and checks its text and its `--json` output.
fn share_prints(options: &[&str], path: &str, answer: &serde_json::Value, expected: (&str, &str)) {
    let api = FakeApi::start();
    let home = logged_in(&api);
    let file = home.path().join("review.md");
    run::write(&file, "# Plan\n");
    let args = [&["share", file.to_str().unwrap()], options].concat();
    api.route("POST", path, 201, answer);
    prints(&home, &args, expected.0);
    api.route("POST", path, 201, answer);
    prints(&home, &[&args[..], &["--json"]].concat(), expected.1);
}

#[test]
fn share_prints_none_when_it_grants_nobody_and_no_column_for_an_update() {
    let summary = json!({"id": FLARE, "title": "Plan", "format": "markdown",
                         "owner": "ana@example.org", "role": "owner", "version": 2,
                         "created": "2026-11-23T10:00:00Z"});
    let created = |people: &[&str]| json!({"share": summary, "granted": people, "responds_to": []});
    share_prints(
        &["--with", "jo@example.org"],
        "/api/shares",
        &created(&["jo@example.org"]),
        (
            "ID                                TITLE  VERSION  GRANTED             IMAGES\n3f9c0a17e2b44d6f8a1c5b7e9d20f4a6  Plan   2        [\"jo@example.org\"]  0\n",
            "{\"schema\":\"flare/share/v1\",\"data\":{\"id\":\"3f9c0a17e2b44d6f8a1c5b7e9d20f4a6\",\"title\":\"Plan\",\"version\":2,\"granted\":[\"jo@example.org\"],\"responds_to\":[],\"images\":0,\"checks\":[]}}\n",
        ),
    );
    share_prints(
        &["--update", FLARE],
        &format!("/api/shares/{FLARE}/versions"),
        &summary,
        (
            "ID                                TITLE  VERSION  IMAGES\n3f9c0a17e2b44d6f8a1c5b7e9d20f4a6  Plan   2        0\n",
            "{\"schema\":\"flare/share/v1\",\"data\":{\"id\":\"3f9c0a17e2b44d6f8a1c5b7e9d20f4a6\",\"title\":\"Plan\",\"version\":2,\"granted\":null,\"responds_to\":null,\"images\":0,\"checks\":[]}}\n",
        ),
    );
    share_prints(
        &["--with", "ana@example.org"],
        "/api/shares",
        &created(&[]),
        (
            "ID                                TITLE  VERSION  GRANTED  IMAGES\n3f9c0a17e2b44d6f8a1c5b7e9d20f4a6  Plan   2        none     0\n",
            "{\"schema\":\"flare/share/v1\",\"data\":{\"id\":\"3f9c0a17e2b44d6f8a1c5b7e9d20f4a6\",\"title\":\"Plan\",\"version\":2,\"granted\":[],\"responds_to\":[],\"images\":0,\"checks\":[]}}\n",
        ),
    );
}
