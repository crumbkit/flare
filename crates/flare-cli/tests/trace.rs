//! The trace context that flare hands its token command and its browser
//! opener. A caller's `TRACEPARENT` makes flare's run part of the caller's
//! trace, and each child names that run as its parent, so the child's own
//! trace joins the run that flare's usage log records.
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
use run::{Home, Ran};
use serde_json::{Value, json};

/// The caller's trace: trace id 4bf9…4736, parent span 00f0…02b7, sampled.
const CALLER_TRACE: &str = "4bf92f3577b34da6a3ce929d0e0e4736";
const CALLER: &str = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";

/// The token that the helper prints.
const TOKEN: &str = "eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiJhZGEifQ.c2lnbmF0dXJl";

/// Runs `command` with the caller's `TRACEPARENT` set, to its end.
fn traced(command: std::process::Command) -> Ran {
    traced_by(command, CALLER)
}

/// Runs `command` with `TRACEPARENT` set to `caller`, to its end.
fn traced_by(mut command: std::process::Command, caller: &str) -> Ran {
    command.env("TRACEPARENT", caller);
    #[expect(clippy::disallowed_methods, reason = "the tests run the built binary")]
    let output = command.output().unwrap();
    Ran::from(output)
}

/// The usage log's last line in `home`.
fn last_line(home: &Home) -> Value {
    let log = std::fs::read_to_string(home.state().join("flare").join("usage.jsonl")).unwrap();
    serde_json::from_str(log.lines().last().unwrap()).unwrap()
}

/// Asserts that the `TRACEPARENT` a child wrote to `seen` carries the
/// caller's trace id and names the run of the usage log's last line as
/// its parent.
fn assert_child_of_the_run(home: &Home, seen: &str) {
    let line = last_line(home);
    assert_eq!(line["trace"], CALLER_TRACE, "{line}");
    let run = line["run"].as_str().unwrap();
    let seen = std::fs::read_to_string(home.path().join(seen)).unwrap();
    let seen = seen.trim_end();
    assert!(
        seen.starts_with(&format!("00-{CALLER_TRACE}-{run}-")),
        "the child saw TRACEPARENT {seen:?}; the run is {run}"
    );
}

/// A home whose config names `api` and a token command that writes the
/// `TRACEPARENT` it sees to seen.txt and prints the token, and whose
/// `flare shares` gets an empty list.
fn token_command_home(api: &FakeApi) -> Home {
    let home = Home::new();
    let seen = home.path().join("seen.txt");
    let helper = home.script(
        "sso-token",
        &format!(
            "printf '%s\\n' \"$TRACEPARENT\" > '{}'\nprintf '%s\\n' '{TOKEN}'\n",
            seen.display()
        ),
    );
    let client = json!({"server": api.origin, "token_command": [helper.display().to_string()]});
    home.write_config(&json!({ "client": client }).to_string());
    api.route(
        "GET",
        "/api/shares",
        200,
        &json!({"items": [], "more": false}),
    );
    home
}

/// The `TRACEPARENT` that the token command saw in `home`.
fn seen(home: &Home) -> String {
    let seen = std::fs::read_to_string(home.path().join("seen.txt")).unwrap();
    seen.trim_end().to_owned()
}

#[test]
fn the_token_command_joins_the_callers_trace_as_a_child_of_flares_run() {
    let api = FakeApi::start();
    let home = token_command_home(&api);
    traced(home.command(&["shares"])).assert_ok();
    assert_child_of_the_run(&home, "seen.txt");
}

#[test]
fn a_callers_invalid_traceparent_starts_a_new_trace_whose_parent_is_flares_run() {
    let api = FakeApi::start();
    let home = token_command_home(&api);
    traced_by(home.command(&["shares"]), "00-not-a-trace-01\nX=1").assert_ok();
    let line = last_line(&home);
    let (trace, run) = (
        line["trace"].as_str().unwrap(),
        line["run"].as_str().unwrap(),
    );
    assert_eq!(trace.len(), 32, "{line}");
    assert_ne!(trace, CALLER_TRACE, "{line}");
    assert_eq!(seen(&home), format!("00-{trace}-{run}-03"));
}

#[test]
fn with_the_usage_log_off_the_token_command_sees_the_callers_traceparent_unchanged() {
    let api = FakeApi::start();
    let home = token_command_home(&api);
    let mut shares = home.command(&["shares"]);
    shares.env("FLARE_USAGE_LOG", "off");
    traced(shares).assert_ok();
    assert_eq!(seen(&home), CALLER);
}

#[test]
fn the_browser_opener_joins_the_callers_trace_as_a_child_of_flares_run() {
    let api = FakeApi::start();
    let home = Home::new();
    let seen = home.path().join("seen.txt");
    let opener = home.script(
        "tracing-opener",
        &format!(
            "printf '%s\\n' \"$TRACEPARENT\" > '{}'\nexit 1\n",
            seen.display()
        ),
    );
    let mut login = home.command(&["login", &api.origin]);
    login
        .env("FLARE_KEYCHAIN", home.keychain())
        .env("FLARE_OPENER", &opener);
    traced(login).assert_failed("flare::opener::failed");
    assert_child_of_the_run(&home, "seen.txt");
}
