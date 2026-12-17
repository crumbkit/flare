//! What the hosted tests and the stand-ins' logs print when something fails.
//! CI's logs are public, so neither may print a value that a run generates:
//! a session, a login code, a sign-in state, a cookie, a token, a table item
//! or a sealing key. These tests read the hosted tests' sources and the
//! workflows, and run `scripts/stand-in-logs.sh` against a fake `docker`.
//! They need no stand-in, so they run on every system.
//!
//! The source check looks for the spellings that print a whole value: the
//! `Debug` form of anything (`{:?}` and `{name:?}`) and a page, a body, a
//! session or a cookie by name. It is a text search and can miss a value
//! printed under another name; [`told`](crate::hosted) and the counts that
//! replace whole values are the way to print instead.

use crate::run::{Home, search_path};
use std::path::{Path, PathBuf};

/// The repository's root.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The test sources whose failure messages CI prints in its hosted job and
/// in the Release workflow's browser job.
const SOURCES: &[&str] = &[
    "crates/flare-cli/tests/hosted_stores.rs",
    "crates/flare-cli/tests/hosted_stores/access.rs",
    "crates/flare-cli/tests/hosted_stores/files.rs",
    "crates/flare-cli/tests/hosted_stores/scripts.rs",
    "crates/flare-cli/tests/hosted_stores/teams.rs",
    "crates/flare-cli/tests/support/hosted.rs",
    "crates/flare-cli/tests/support/tls_provider.rs",
];

/// Spellings in a failure message that print a whole value.
const WHOLE: &[&str] = &[
    ":?}",
    ":#?}",
    "{body}",
    "{page}",
    "{before}",
    "{after}",
    "{session}",
    "{cookie}",
    "{set}",
    "\", body",
    "\", page",
    "\", session",
    "\", cookie",
];

#[test]
fn no_failure_message_of_a_hosted_test_prints_a_whole_reply_a_page_a_cookie_or_a_table_item() {
    let mut found = Vec::new();
    for source in SOURCES {
        let text = std::fs::read_to_string(root().join(source)).unwrap();
        for (number, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            for spelling in WHOLE {
                if line.contains(spelling) {
                    found.push(format!("{source}:{}: {spelling}", number + 1));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "these lines print a whole value:\n{}",
        found.join("\n")
    );
}

#[test]
fn no_workflow_prints_a_stand_ins_whole_log_and_both_print_the_named_parts_after_a_failure() {
    for workflow in ["ci.yml", "release.yml"] {
        let text =
            std::fs::read_to_string(root().join(".github/workflows").join(workflow)).unwrap();
        assert!(
            !text.contains("docker logs"),
            "{workflow} prints a stand-in's log itself"
        );
        assert!(
            text.contains("run: sh scripts/stand-in-logs.sh"),
            "{workflow} does not print the stand-ins' logs through scripts/stand-in-logs.sh"
        );
    }
}

/// A fake `docker` whose stand-ins wrote lines that name the access key,
/// quote a request and quote a table item.
const DOCKER: &str = r#"case "$1" in
inspect) printf '%s is running, exit code 0, out of memory false\n' "$4" ;;
logs)
  if [ "$3" = s3 ]; then
    printf '%s\n' \
      '2026-12-17T08:31:02.123456789Z I1217 08:31:02.123456 auth_credentials.go:123 access key flaretest signed GET /files?X-Amz-Credential=flaretest%2F' \
      '2026-12-17T08:31:03.000000000Z E1217 08:31:03.000000 s3api_server.go:45 dial tcp: connection refused for flaretestsecret'
  else
    printf '%s\n' \
      '2026-12-17T08:31:01.000000000Z Port:	8000' \
      '2026-12-17T08:31:04.000000000Z com.amazonaws.local.LocalDDBServiceException: item {"pk":"SESS#5e5e5e"}' \
      '2026-12-17T08:31:04.000000000Z 	at com.amazonaws.local.Handler.put(Handler.java:12)'
  fi ;;
esac
"#;

#[test]
fn the_stand_ins_logs_print_the_source_lines_settings_and_exceptions_and_no_key_request_or_item() {
    let home = Home::new();
    let fake = home.path().join("bin");
    std::fs::create_dir_all(&fake).unwrap();
    home.script("bin/docker", DOCKER);
    let mut path = std::ffi::OsString::from(&fake);
    path.push(":");
    path.push(search_path());
    #[expect(
        clippy::disallowed_methods,
        reason = "the test runs the workflow's script with a fake docker"
    )]
    let output = std::process::Command::new("sh")
        .arg(root().join("scripts/stand-in-logs.sh"))
        .env("PATH", path)
        .output()
        .unwrap();
    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "the script failed: {}",
        output.status
    );
    for part in [
        "dynamodb is running, exit code 0, out of memory false",
        "s3 is running, exit code 0, out of memory false",
        "I1217 08:31:02.123456 auth_credentials.go:123",
        "s3api_server.go:45",
        "connection refused",
        "Port:\t8000",
        "com.amazonaws.local.LocalDDBServiceException",
        "at com.amazonaws.local.Handler.put(Handler.java:12)",
    ] {
        assert!(printed.contains(part), "the script printed no {part}");
    }
    for value in ["flaretest", "X-Amz", "SESS#", "5e5e5e", "/files"] {
        assert!(!printed.contains(value), "the script printed {value}");
    }
}
