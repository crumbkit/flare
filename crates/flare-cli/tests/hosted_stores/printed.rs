//! What the hosted tests, the log-redaction tests and the stand-ins' logs
//! print when something fails. CI's logs are public, so none may print a
//! value that a run generates: a session, a login code, a sign-in state, a
//! cookie, a token, a table item, a sealing key, or a log that holds one.
//! These tests read the tests' sources and the workflows, and run
//! `scripts/stand-in-logs.sh` against a fake `docker`. They need no stand-in.
//! The default filter of .config/nextest.toml leaves out the hosted_stores
//! binary, so they run in CI's hosted job and in a local run with
//! `--ignore-default-filter`, and not in a plain `cargo nextest run`.
//!
//! The source check looks inside the arguments of `assert!`, `assert_eq!`,
//! `assert_ne!`, `panic!`, `unreachable!` and `.expect(` for the spellings
//! that print a whole value: the `Debug` form of anything (`{:?}` and
//! `{name:?}`), and a page, a body, a session, a cookie, a redirect or a log
//! by name, inline (`{page}`) or as a whole argument (`"{}", page`). It reads
//! each source as one text with its comment lines left out and each run of
//! white space made one space, so an argument that rustfmt wraps onto the
//! next line is still seen. A name counts as an argument only when `,`, `)`
//! or `[` follows it, so `cookies_told(&set)` and `text.lines()` do not
//! count.
//!
//! flare-server's harness hands a test each JSON reply as a `Json`, whose
//! `Display` and `Debug` print only its shape and problem code, so a message
//! that names a parsed reply, such as `{list}`, prints no value. The source
//! check counts `.into_value()`, which takes the whole value back out, and a
//! second check refuses a flare-server test that parses a reply's body into
//! a bare `serde_json::Value` in place of a `Json`.
//!
//! It is a text search and misses these:
//! - a value printed under a name that is not on the list, such as `{x}`;
//! - a value printed as an expression, such as
//!   `"{}", response.text().await.unwrap()`, or a field, such as `reply.body`;
//! - a message built before the call, such as a `format!` whose text is
//!   then passed by another name;
//! - a call that prints and is not on the list, such as `unwrap_or_else`
//!   with a `panic!` inside a closure that a macro builds;
//! - the two sides of an `assert_eq!` or `assert_ne!`, which the macro prints
//!   in their `Debug` form when it fails;
//! - an `unwrap` or `expect` on an error whose `Debug` form holds a value,
//!   such as a reqwest error that holds a URL with a query;
//! - every test source that is not on the list below.
//!
//! [`told`](crate::hosted), the counts and the fixed sentences that replace
//! whole values are the way to print instead.

use crate::run::{Home, search_path};
use std::path::{Path, PathBuf};

/// The repository's root.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The test sources whose failure messages CI prints: the hosted tests of
/// its hosted job and of the Release workflow's browser job, flare-server's
/// hosted, sign-in, share API and usage tests, and the tests that check a
/// log or a `Debug` output for a secret.
const SOURCES: &[&str] = &[
    "crates/flare-cli/tests/hosted_stores.rs",
    "crates/flare-cli/tests/hosted_stores/access.rs",
    "crates/flare-cli/tests/hosted_stores/files.rs",
    "crates/flare-cli/tests/hosted_stores/scripts.rs",
    "crates/flare-cli/tests/hosted_stores/teams.rs",
    "crates/flare-cli/tests/support/hosted.rs",
    "crates/flare-cli/tests/support/tls_provider.rs",
    "crates/flare-server/tests/server/api.rs",
    "crates/flare-server/tests/server/domain_rule.rs",
    "crates/flare-server/tests/server/hosted.rs",
    "crates/flare-server/tests/server/hosted_sign_in.rs",
    "crates/flare-server/tests/server/proxied.rs",
    "crates/flare-server/tests/server/usage.rs",
    "crates/flare-server/tests/hosted_log.rs",
    "crates/flare-server/tests/proxy_log.rs",
    "crates/flare-auth-oidc/tests/redaction.rs",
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
    "{cookies}",
    "{set}",
    "{impostor}",
    "{bad}",
    "{location}",
    "{text}",
    "{good}",
    "{debug}",
    "{output}",
    "{shown}",
    "{secret}",
    "\", body",
    "\", page",
    "\", session",
    "\", cookie",
    "\", cookies",
    "\", set",
    "\", location",
    "\", text",
    "\", shown",
    ".into_value()",
];

/// `text` with its comment lines left out and each run of white space made
/// one space, beside the line on which each kept byte stands.
fn joined(text: &str) -> (String, Vec<usize>) {
    let mut out = String::new();
    let mut lines = Vec::new();
    for (number, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        for word in line.split_whitespace() {
            if !out.is_empty() {
                out.push(' ');
                lines.push(number + 1);
            }
            out.push_str(word);
            lines.extend(std::iter::repeat_n(number + 1, word.len()));
        }
    }
    (out, lines)
}

/// The calls whose arguments a failed test prints.
const PRINTERS: &[&str] = &[
    "assert!(",
    "assert_eq!(",
    "assert_ne!(",
    "panic!(",
    "unreachable!(",
    ".expect(",
];

/// The end of the call whose `(` is the last byte of `text[..start]`: the
/// byte after its `)`. A `(` or `)` inside a string or a character counts
/// for nothing.
fn call_end(text: &str, start: usize) -> usize {
    let bytes = text.as_bytes();
    let (mut depth, mut at, mut quoted) = (1, start, false);
    while at < bytes.len() && depth > 0 {
        match (quoted, bytes[at]) {
            (true, b'\\') => at += 1,
            (_, b'"') => quoted = !quoted,
            (false, b'\'') if bytes.get(at + 2) == Some(&b'\'') => at += 2,
            (false, b'(') => depth += 1,
            (false, b')') => depth -= 1,
            _ => {}
        }
        at += 1;
    }
    at
}

/// The lines of `text` on which a spelling of [`WHOLE`] starts inside the
/// arguments of a call in [`PRINTERS`], each with the spelling. A name after
/// `", ` counts only as a whole argument: followed by `,`, `)` or `[`, so
/// `cookies_told(&set)` and `text.len()` do not count.
fn whole_values(text: &str) -> Vec<(usize, &'static str)> {
    let (joined, lines) = joined(text);
    let mut found = Vec::new();
    for printer in PRINTERS {
        for (at, _) in joined.match_indices(printer) {
            let start = at + printer.len();
            let call = &joined[start..call_end(&joined, start)];
            for spelling in WHOLE {
                for (inside, _) in call.match_indices(spelling) {
                    let rest = call[inside + spelling.len()..].trim_start();
                    let argument = !spelling.starts_with('"')
                        || rest.starts_with([',', ')', '['])
                        || rest.is_empty();
                    if argument {
                        found.push((lines[start + inside], *spelling));
                    }
                }
            }
        }
    }
    found.sort_unstable();
    found.dedup();
    found
}

#[test]
fn the_source_check_sees_a_wrapped_argument_and_a_whole_name_and_skips_a_comment_and_a_longer_name()
{
    let source = r#"
        assert!(
            ok,
            "{}",
            page
        );
        // assert!(ok, "{}", cookie);
        assert!(ok, "{}", cookies_told(&set));
        assert!(ok, "{}", cookies[0]);
        assert!(ok, "{impostor}");
        assert!(ok, "{} lines", text.lines().count());
        let shown = format!("{:?}", page);
        assert_eq!(
            reply.status,
            200,
            "{}",
            body
        );
        let sorted = names.map(|name| name.split(')').next()).expect("a name");
    "#;
    assert_eq!(
        whole_values(source),
        [
            (4, "\", page"),
            (9, "\", cookies"),
            (10, "{impostor}"),
            (16, "\", body")
        ]
    );
}

#[test]
fn no_failure_message_of_a_hosted_test_prints_a_whole_reply_a_page_a_cookie_or_a_table_item() {
    let mut found = Vec::new();
    for source in SOURCES {
        let text = std::fs::read_to_string(root().join(source)).unwrap();
        for (line, spelling) in whole_values(&text) {
            found.push(format!("{source}:{line}: {spelling}"));
        }
    }
    assert!(
        found.is_empty(),
        "these lines print a whole value:\n{}",
        found.join("\n")
    );
}

/// Spellings that parse a reply's body into a bare `serde_json::Value`,
/// whose `Display` prints every value in it.
const BARE: &[&str] = &[
    "from_str::<Value>(&",
    "from_str::<serde_json::Value>(&",
    ": Value = serde_json::from_str(&",
    ": serde_json::Value = serde_json::from_str(&",
];

/// The lines of `text` on which a spelling of [`BARE`] starts.
fn bare_parses(text: &str) -> Vec<(usize, &'static str)> {
    let (joined, lines) = joined(text);
    let mut found = Vec::new();
    for spelling in BARE {
        for (at, _) in joined.match_indices(spelling) {
            found.push((lines[at], *spelling));
        }
    }
    found.sort_unstable();
    found
}

/// flare-server's test sources, apart from the file that defines `Json`.
fn server_sources() -> Vec<PathBuf> {
    let mut sources = Vec::new();
    let mut folders = vec![root().join("crates/flare-server/tests")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|ext| ext == "rs")
                && !path.ends_with("support/body.rs")
            {
                sources.push(path);
            }
        }
    }
    sources.sort();
    sources
}

#[test]
fn the_source_check_sees_a_parsed_reply_taken_out_whole_and_a_bare_parse() {
    let source = r#"
        let (status, list) = api.read("GET", "/api/shares", None).await;
        assert_eq!(status, 200, "{list}");
        assert_eq!(status, 200, "{}", list.into_value());
        let shared: Value =
            serde_json::from_str(&reply.body).unwrap();
        let problem = serde_json::from_str::<serde_json::Value>(&reply.body);
        let report: UsageReport = serde_json::from_str(&reply.body).unwrap();
    "#;
    assert_eq!(whole_values(source), [(4, ".into_value()")]);
    assert_eq!(
        bare_parses(source),
        [
            (5, ": Value = serde_json::from_str(&"),
            (7, "from_str::<serde_json::Value>(&")
        ]
    );
}

#[test]
fn no_flare_server_test_parses_a_reply_into_a_bare_value_or_prints_one_taken_out() {
    let mut found = Vec::new();
    for path in server_sources() {
        let text = std::fs::read_to_string(&path).unwrap();
        let source = path
            .strip_prefix(root())
            .unwrap_or(&path)
            .display()
            .to_string();
        for (line, spelling) in bare_parses(&text) {
            found.push(format!("{source}:{line}: {spelling}"));
        }
        for (line, spelling) in whole_values(&text) {
            if spelling == ".into_value()" {
                found.push(format!("{source}:{line}: {spelling}"));
            }
        }
    }
    assert!(
        found.is_empty(),
        "these lines parse a reply into a bare value or print one whole:\n{}",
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

#[test]
fn told_hides_a_view_token() {
    use crate::view_token::hidden;
    assert_eq!(hidden("/v/5e5e5e5e5e5e"), "/v/<token>");
    assert_eq!(hidden("/v/5e5e5e5e5e5e/more"), "/v/<token>/more");
}

#[test]
fn told_prints_a_path_that_holds_no_view_token_whole() {
    use crate::view_token::hidden;
    assert_eq!(hidden("/flare/abc"), "/flare/abc");
    assert_eq!(hidden("/view/abc"), "/view/abc");
}
