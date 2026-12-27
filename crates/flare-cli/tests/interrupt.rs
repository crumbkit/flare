//! Ctrl-C during a share command: flare ends the program it started (the
//! token command, the Keychain program or the opener), writes its usage
//! line marked as interrupted, and then ends as SIGINT ends a program. A
//! token command that finishes leaves the line as before. A failed check
//! of the Ctrl-C run prints no token, header or server address; a failed
//! login, logout or listing before or after it prints flare's output,
//! which names the fake server's loopback address.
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

use api::{FakeApi, Fakes as _, TOKEN_ID};
use run::Home;
use serde_json::{Value, json};
use std::os::unix::process::ExitStatusExt as _;
use std::process::{Command, Stdio};
use std::time::Duration;

/// The token that the finishing token command prints.
const PROXY_TOKEN: &str = "eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiJhZGEifQ.c2lnbmF0dXJl";

/// A home whose config names `api` and a token command with `body`.
fn with_token_command(api: &FakeApi, body: &str) -> Home {
    let home = Home::new();
    let helper = home.script("sso-token", body);
    let client = json!({"server": api.origin, "token_command": [helper.display().to_string()]});
    home.write_config(&json!({ "client": client }).to_string());
    home
}

/// Each line of flare's usage log in `home`, parsed.
fn usage(home: &Home) -> Vec<Value> {
    std::fs::read_to_string(home.state().join("flare").join("usage.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// Waits up to `limit` for `done`, checking every 20 ms.
#[expect(
    clippy::disallowed_methods,
    reason = "the test polls a process and a file that another process changes, which no signal reports"
)]
fn within(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let started = flare_core::clock::instant();
    while flare_core::clock::elapsed(started) < limit {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    done()
}

/// Whether a process with the id `pid` still runs.
#[expect(
    clippy::disallowed_methods,
    reason = "the test asks kill whether the token command still runs"
)]
fn alive(pid: &str) -> bool {
    Command::new("kill")
        .args(["-0", pid])
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success()
}

/// Starts `flare`, waits until the program it started writes its process
/// id to `pid_file`, sends flare SIGINT, and checks that flare ends as
/// SIGINT ends a program, that the program has ended, and that flare wrote
/// one usage line marked as interrupted.
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test starts the built binary, sends it SIGINT with kill and waits for it"
)]
fn interrupt_while_held(home: &Home, mut flare: Command, pid_file: &std::path::Path) {
    let mut flare: std::process::Child = flare
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let read_pid = || std::fs::read_to_string(pid_file).unwrap_or_default();
    if !within(Duration::from_secs(10), || read_pid().ends_with('\n')) {
        let _ = flare.kill();
        let _ = flare.wait();
        panic!("the program flare starts did not start");
    }
    let pid = read_pid().trim().to_owned();
    let status = Command::new("kill")
        .args(["-INT", &flare.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success(), "kill -INT failed");
    let ended = flare.wait().unwrap();
    assert_eq!(ended.signal(), Some(2), "flare ended with {ended:?}");
    let gone = within(Duration::from_secs(3), || !alive(&pid));
    if !gone {
        let _ = Command::new("kill").args(["-KILL", &pid]).status();
    }
    assert!(
        gone,
        "the program flare started still runs after flare ended"
    );
    let lines = usage(home);
    assert_eq!(lines.len(), 1, "flare wrote {} usage lines", lines.len());
    assert!(
        lines[0]["interrupted"] == true,
        "the usage line is not marked as interrupted"
    );
}

/// Each request that `api` received as its method and path only, so a
/// failure prints no header, token or server address.
fn requested(api: &FakeApi) -> Vec<String> {
    api.requests()
        .iter()
        .map(|request| format!("{} {}", request.method, request.target))
        .collect()
}

#[test]
fn ctrl_c_ends_the_token_command_and_writes_the_usage_line() {
    let api = FakeApi::start();
    let home = with_token_command(
        &api,
        "echo $$ > \"$HOME/../token-command.pid\"\nexec sleep 30\n",
    );
    let pid_file = home.path().join("token-command.pid");
    interrupt_while_held(&home, home.command(&["shares"]), &pid_file);
    assert!(api.requests().is_empty());
}

/// A login that Ctrl-C stops while the Keychain program holds its new
/// token leaves the earlier login, and `flare logout` revokes the token
/// that the Keychain holds and deletes it.
#[test]
fn ctrl_c_during_the_keychain_save_leaves_a_login_that_logout_can_end() {
    let api = FakeApi::start();
    let home = Home::new();
    api.issue();
    home.sharing(&["login", &api.origin]).assert_ok();
    let newer_id = "fedcba9876543210fedcba9876543210";
    let newer = format!("flare_{newer_id}_NEWERnewerNEWERnewerNEWERnewerNEWERnewer123");
    api.issue_token(newer_id, &newer);
    // The Keychain program saves the token, then holds: the program gets
    // no environment, so the script names every path in full.
    let keychain = home.keychain();
    let pid_file = home.path().join("keychain.pid");
    let held = home.script(
        "keychain-saves-then-holds",
        &format!(
            "if [ \"$1\" = \"-i\" ]; then\n  '{keychain}' \"$@\"\n  echo $$ > '{pid}'\n  exec sleep 30\nfi\nexec '{keychain}' \"$@\"\n",
            keychain = keychain.display(),
            pid = pid_file.display(),
        ),
    );
    let mut login = home.command(&["login", &api.origin]);
    login
        .env("FLARE_KEYCHAIN", &held)
        .env("FLARE_OPENER", home.path().join("login-opener"));
    std::fs::remove_file(home.state().join("flare").join("usage.jsonl")).unwrap();
    interrupt_while_held(&home, login, &pid_file);
    assert!(
        home.keychain_item() == Some(format!("{} {newer}", api.origin)),
        "the Keychain does not hold the newer token for the server"
    );
    api.route(
        "DELETE",
        &format!("/api/tokens/{newer_id}"),
        204,
        &Value::Null,
    );
    home.sharing(&["logout", "--yes"]).assert_ok();
    let revoked = api.requests_to(&format!("/api/tokens/{newer_id}"));
    assert_eq!(revoked.len(), 1, "{:?}", requested(&api));
    assert!(
        api.requests_to(&format!("/api/tokens/{TOKEN_ID}"))
            .is_empty(),
        "{:?}",
        requested(&api)
    );
    assert!(
        home.keychain_item().is_none(),
        "the Keychain still holds an item after logout"
    );
}

/// A login that Ctrl-C stops before the Keychain program saves the new
/// token leaves the earlier login: the Keychain item and login.json are
/// unchanged, and `flare logout` revokes the earlier token. The new token
/// is in no file, flare sends no request to revoke it, and it was issued
/// under the earlier login's label, so it stays active on the server until
/// it expires or the next login there revokes it by that label.
#[test]
fn ctrl_c_before_the_keychain_saves_keeps_the_earlier_login() {
    let api = FakeApi::start();
    let home = Home::new();
    api.issue();
    home.sharing(&["login", &api.origin]).assert_ok();
    let earlier = home.keychain_item();
    let saved = home.state().join("flare").join("login.json");
    let earlier_login = std::fs::read(&saved).unwrap();
    let newer_id = "fedcba9876543210fedcba9876543210";
    let newer = format!("flare_{newer_id}_NEWERnewerNEWERnewerNEWERnewerNEWERnewer123");
    api.issue_token(newer_id, &newer);
    // The Keychain program holds before it saves: the program gets no
    // environment, so the script names every path in full.
    let keychain = home.keychain();
    let pid_file = home.path().join("keychain.pid");
    let held = home.script(
        "keychain-holds-before-saving",
        &format!(
            "if [ \"$1\" = \"-i\" ]; then\n  echo $$ > '{pid}'\n  exec sleep 30\nfi\nexec '{keychain}' \"$@\"\n",
            keychain = keychain.display(),
            pid = pid_file.display(),
        ),
    );
    let mut login = home.command(&["login", &api.origin]);
    login
        .env("FLARE_KEYCHAIN", &held)
        .env("FLARE_OPENER", home.path().join("login-opener"));
    std::fs::remove_file(home.state().join("flare").join("usage.jsonl")).unwrap();
    interrupt_while_held(&home, login, &pid_file);
    let exchanges = api.requests_to("/api/tokens/exchange");
    assert_eq!(exchanges.len(), 2, "{:?}", requested(&api));
    assert!(
        exchanges[1].json()["label"] == exchanges[0].json()["label"],
        "the new token was issued under another label than the earlier login's"
    );
    assert!(
        home.keychain_item() == earlier,
        "the Keychain no longer holds the earlier login's item"
    );
    assert!(
        std::fs::read(&saved).unwrap() == earlier_login,
        "login.json changed"
    );
    assert!(
        api.requests_to(&format!("/api/tokens/{newer_id}"))
            .is_empty(),
        "{:?}",
        requested(&api)
    );
    api.route(
        "DELETE",
        &format!("/api/tokens/{TOKEN_ID}"),
        204,
        &Value::Null,
    );
    home.sharing(&["logout", "--yes"]).assert_ok();
    let revoked = api.requests_to(&format!("/api/tokens/{TOKEN_ID}"));
    assert_eq!(revoked.len(), 1, "{:?}", requested(&api));
    assert!(
        home.keychain_item().is_none(),
        "the Keychain still holds an item after logout"
    );
}

/// Ctrl-C while the opener runs ends the opener.
#[test]
fn ctrl_c_ends_the_opener_and_writes_the_usage_line() {
    let api = FakeApi::start();
    let home = Home::new();
    let pid_file = home.path().join("opener.pid");
    let opener = home.script(
        "held-opener",
        &format!("echo $$ > '{}'\nexec sleep 30\n", pid_file.display()),
    );
    let mut login = home.command(&["login", &api.origin]);
    login
        .env("FLARE_KEYCHAIN", home.keychain())
        .env("FLARE_OPENER", &opener);
    interrupt_while_held(&home, login, &pid_file);
    assert!(api.requests_to("/api/tokens/exchange").is_empty());
}

#[test]
fn a_token_command_that_finishes_leaves_the_usage_line_as_before() {
    let api = FakeApi::start();
    let home = with_token_command(&api, &format!("printf '%s\\n' '{PROXY_TOKEN}'\n"));
    api.route(
        "GET",
        "/api/shares",
        200,
        &json!({"items": [], "more": false}),
    );
    home.sharing(&["shares"]).assert_ok();
    let lines = usage(&home);
    assert_eq!(lines.len(), 1, "flare wrote {} usage lines", lines.len());
    assert!(
        lines[0]["interrupted"] != true,
        "the usage line is marked as interrupted"
    );
}
