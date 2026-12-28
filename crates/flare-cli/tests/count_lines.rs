//! The count line of each list command that needs a flare server, against
//! a fake share API. crumbkit's one-screen check reads a list's count line
//! from the command's help examples, and these commands' examples need a
//! server, so the convention suite skips them and these tests run each
//! command with `--limit 1` against an answer of more than one row.
//!
//! `flare grants`, `flare requests` and `flare comments` page with a
//! default and a maximum equal to the server's own limit, so their `--json`
//! keeps every row the server can send while their text stops at 20 rows.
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
use run::{Home, Ran};
use serde_json::{Value, json};

/// A share cursor of `scope=mine` that flare wrote.
const MINE_CURSOR: &str = "fs1.AAAAAABpJIEAqqqqqqqqqqqqqqqqqqqqqg";

/// A home whose person is logged in to `api`.
fn logged_in(api: &FakeApi) -> Home {
    let home = Home::new();
    api.issue();
    home.sharing(&["login", &api.origin]).assert_ok();
    home
}

/// A grant of `flare grants` to the person `n`.
fn grant(n: usize) -> Value {
    json!({"grantee": format!("p{n}@example.org"), "kind": "person", "role": "reader",
           "state": "active", "granted_by": "ana@example.org", "created": "2026-11-23T10:00:00Z"})
}

/// An access request of `flare requests` from the person `n`.
fn request(n: usize) -> Value {
    json!({"requester": format!("p{n}@example.org"), "flare": FLARE, "title": "Plans",
           "asked": "2026-12-13T10:00:00Z"})
}

/// A comment of `flare comments`, numbered `n`.
fn comment(n: usize) -> Value {
    json!({"kind": "comment", "id": format!("{n:032x}"), "flare": FLARE, "by": "jo@example.org",
           "body": format!("Comment {n}"), "at": "2026-11-23T11:00:00Z", "replies": []})
}

/// A share summary, numbered `n`.
fn share(n: usize) -> Value {
    json!({"id": format!("{n:032x}"), "title": format!("Share {n}"), "format": "markdown",
           "owner": "ana@example.org", "role": "reader", "version": 2,
           "created": "2026-11-23T10:00:00Z"})
}

/// The answer to each list command: its command words, the path the fake
/// answers on and the answer, with `rows` rows.
fn answers(rows: usize) -> Vec<(Vec<String>, String, Value)> {
    let each = |make: fn(usize) -> Value| (0..rows).map(make).collect::<Vec<Value>>();
    let words = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect();
    let teams: Vec<Value> = (0..rows)
        .map(|n| {
            json!({"name": format!("team{n}"), "owner": "ana@example.org",
                        "managed_by": "flare", "role": "owner", "members": 2,
                        "created": "2026-11-23T10:00:00Z"})
        })
        .collect();
    let people: Vec<Value> = (0..rows)
        .map(|n| {
            json!({"person": format!("p{n}@example.org"), "last_shared": "2026-12-10T09:00:00Z",
                        "shares": 1})
        })
        .collect();
    let activity: Vec<Value> = (0..rows)
        .map(|n| {
            json!({"kind": "comment", "flare": FLARE, "comment": format!("{n:032x}"),
                        "by": "jo@example.org", "body": "A comment", "at": "2026-11-23T11:00:00Z"})
        })
        .collect();
    vec![
        (
            words(&["grants", FLARE]),
            format!("/api/grants/{FLARE}"),
            json!({"flare": FLARE, "items": each(grant)}),
        ),
        (
            words(&["requests"]),
            "/api/access-requests".to_owned(),
            json!({"items": each(request), "more": false}),
        ),
        (
            words(&["comments", FLARE]),
            "/api/comments".to_owned(),
            json!({"flare": FLARE, "items": each(comment)}),
        ),
        (
            words(&["teams", "list"]),
            "/api/teams".to_owned(),
            json!({"items": teams}),
        ),
        (
            words(&["recipients", "list"]),
            "/api/recipients".to_owned(),
            json!({"items": people}),
        ),
        // The server pages shares and activity itself, so each answer says
        // that more follow.
        (
            words(&["shares"]),
            "/api/shares".to_owned(),
            json!({"items": each(share), "more": true, "next": MINE_CURSOR}),
        ),
        (
            words(&["activity", FLARE]),
            "/api/activity".to_owned(),
            json!({"items": activity, "cursor": "fc1.AAAAAAAAAAU", "more": true}),
        ),
        (
            words(&["search", "x"]),
            "/api/search".to_owned(),
            json!({"query": "x", "parsed": [], "items": each(share), "partial": false}),
        ),
    ]
}

/// Runs `words` with `extra` against `answer` on `path`, and returns what
/// it printed.
fn run(words: &[String], path: &str, answer: &Value, extra: &[&str]) -> Ran {
    let api = FakeApi::start();
    let home = logged_in(&api);
    api.route("GET", path, 200, answer);
    let args: Vec<&str> = words
        .iter()
        .map(String::as_str)
        .chain(extra.iter().copied())
        .collect();
    let ran = home.sharing(&args);
    ran.assert_ok();
    ran
}

#[test]
fn each_server_list_that_leaves_rows_out_says_so_and_names_the_command_for_the_rest() {
    for (words, path, answer) in answers(3) {
        let ran = run(&words, path.as_str(), &answer, &["--limit", "1"]);
        let line = ran.stderr.lines().next().unwrap_or_default();
        let all = format!("`flare {} --all` prints", words.join(" "));
        let counted = line
            .split(' ')
            .next()
            .is_some_and(|count| count.parse::<usize>().is_ok());
        assert!(
            counted && line.contains(&all),
            "flare {} --limit 1 printed {line:?}",
            words.join(" ")
        );
    }
}

#[test]
fn grants_requests_and_comments_keep_every_row_in_json_and_stop_text_at_twenty() {
    for (words, path, answer) in answers(30).into_iter().take(3) {
        let json = run(&words, path.as_str(), &answer, &["--json"]);
        let printed: Value = serde_json::from_str(&json.stdout).unwrap();
        assert_eq!(printed["data"].as_array().unwrap().len(), 30, "{printed}");
        assert_eq!(printed["truncated"], false, "{printed}");
        let text = run(&words, path.as_str(), &answer, &[]);
        assert!(text.stderr.starts_with("20 of 30 "), "{}", text.all());
    }
}

#[test]
fn grants_requests_and_comments_take_the_servers_own_limit_and_refuse_one_more() {
    for (words, limit) in [
        (&["grants", FLARE][..], flare_core::MAX_GRANTS),
        (&["requests"][..], flare_core::MAX_LISTED_REQUESTS),
        (&["comments", FLARE][..], flare_core::MAX_COMMENTS_PER_FLARE),
    ] {
        let home = Home::new();
        let with = |limit: usize| {
            let limit = limit.to_string();
            let args: Vec<&str> = words.iter().copied().chain(["--limit", &limit]).collect();
            home.run(&args)
        };
        // The command line passes parsing and stops only for the missing login.
        with(limit).assert_failed("flare::login::needed");
        with(limit + 1).assert_refused_naming("--limit");
    }
}
