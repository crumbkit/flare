//! Ctrl-C during a share command: flare ends the token command it started,
//! writes its usage line marked as interrupted, and then ends as SIGINT
//! ends a program. A token command that finishes leaves the line as
//! before.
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

use api::{FakeApi, Fakes as _};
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

#[test]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test starts the built binary, sends it SIGINT with kill and waits for it"
)]
fn ctrl_c_ends_the_token_command_and_writes_the_usage_line() {
    let api = FakeApi::start();
    let home = with_token_command(
        &api,
        "echo $$ > \"$HOME/../token-command.pid\"\nexec sleep 30\n",
    );
    let pid_file = home.path().join("token-command.pid");
    let mut flare: std::process::Child = home
        .command(&["shares"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let read_pid = || std::fs::read_to_string(&pid_file).unwrap_or_default();
    assert!(
        within(Duration::from_secs(10), || read_pid().ends_with('\n')),
        "the token command did not start"
    );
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
    assert!(gone, "the token command still runs after flare ended");
    let lines = usage(&home);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0]["interrupted"], true, "{lines:?}");
    assert!(api.requests().is_empty());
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
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_ne!(lines[0]["interrupted"], true, "{lines:?}");
}
