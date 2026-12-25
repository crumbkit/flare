//! Unit tests of how `flare requests` writes a request's time and its
//! count line.

use super::RequestsSummary;
use crate::codes::{Failed, SharingFailed};
use flare_contract::AccessRequestRow;
use flare_core::{Person, ShareId};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SHARE: &str = "3f9c0a17e2b44d6f8a1c5b7e9d20f4a6";

/// `requester`'s request for `share`, as the server sends it.
fn sent(share: &str, requester: &str) -> AccessRequestRow {
    AccessRequestRow {
        requester: requester.to_owned(),
        flare: share.to_owned(),
        title: "Plan".to_owned(),
        asked: "2026-12-13T10:00:00Z".to_owned(),
    }
}

/// 2026-12-13T10:00:00Z, the time of [`sent`]'s request.
fn asked() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_797_156_000)
}

#[test]
fn a_request_shows_how_long_ago_it_was_asked_in_text_and_the_time_in_json() {
    use clap::CommandFactory as _;
    let now = asked() + Duration::from_secs(3 * 86_400 + 3_600);
    let row = super::row(
        sent(SHARE, "sam@example.org"),
        "https://flare.example",
        now,
        &mut crate::cli::Cli::command(),
    )
    .unwrap();
    assert_eq!(row.asked.to_string(), "3d");
    let written = serde_json::to_value(&row).unwrap();
    assert_eq!(written["asked"], "2026-12-13T10:00:00.000Z");
    assert!(written.get("day").is_none(), "{written}");
}

#[test]
fn a_request_whose_time_is_not_rfc_3339_is_a_bad_answer() {
    use clap::CommandFactory as _;
    let mut flare = crate::cli::Cli::command();
    for text in [
        "",
        "yesterday",
        "2026-13-01T00:00:00Z",
        "26-12-13T00:00:00Z",
    ] {
        let mut request = sent(SHARE, "sam@example.org");
        text.clone_into(&mut request.asked);
        let row = super::row(request, "https://flare.example", asked(), &mut flare);
        assert!(
            matches!(row, Err(Failed::Sharing(SharingFailed::BadAnswer { .. }))),
            "{text:?}: {row:?}"
        );
    }
}

#[test]
fn the_malformed_flare_id_message_names_the_id() {
    use clap::CommandFactory as _;
    let row = super::row(
        sent("not-a-flare-id", "sam@example.org"),
        "https://flare.example",
        asked(),
        &mut crate::cli::Cli::command(),
    );
    let Err(Failed::Sharing(SharingFailed::BadAnswer { problem, .. })) = row else {
        panic!("a malformed flare id is not a bad answer");
    };
    assert_eq!(
        problem,
        "an access request names the flare \"not-a-flare-id\", which is not a flare id"
    );
}

#[test]
fn the_count_line_names_one_many_or_the_newest_hundred_with_a_blank_line_and_is_empty_for_none() {
    let line = |count, more| RequestsSummary { count, more }.to_string();
    assert_eq!(line(0, false), "");
    assert_eq!(line(1, false), "1 live request on flares you own.\n\n");
    assert_eq!(
        line(2, false),
        "2 live requests on flares you own, newest first.\n\n"
    );
    assert_eq!(
        line(100, true),
        "The 100 newest live requests on flares you own. Older ones are not shown.\n\n"
    );
}

#[test]
fn each_row_prints_its_grant_command_as_its_one_child_line() {
    use crumbkit::Row as _;
    let row = super::RequestRow {
        requester: "sam@example.org".to_owned(),
        asked: crumbkit::Age::since(asked(), asked()),
        title: "Plan".to_owned(),
        flare: "3f9c0a17e2b44d6f8a1c5b7e9d20f4a6".to_owned(),
        grant: "flare grant 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6 --with sam@example.org".to_owned(),
    };
    let children = super::RequestRow::CHILDREN.expect("child lines");
    assert_eq!(children.lines_for(&row), vec![row.grant.clone()]);
}

#[test]
fn the_grant_line_renders_against_flares_own_grant_command_and_quotes_each_value() {
    use clap::CommandFactory as _;
    let mut flare = crate::cli::Cli::command();
    let share = ShareId::try_from(SHARE).unwrap();
    let mut line =
        |requester| super::grant_call(&share, &Person::try_from(requester).unwrap(), &mut flare);
    assert_eq!(
        line("sam@example.org"),
        format!("flare grant {SHARE} --with sam@example.org")
    );
    assert_eq!(
        line("o'brien$(x)@x.example"),
        format!("flare grant {SHARE} --with 'o'\\''brien$(x)@x.example'")
    );
    // The render goes through flare's commands, not the fallback: a call
    // that names a command flare lacks is refused.
    let missing = crumbkit::Call::new(&["grants-of"]).value("id", SHARE);
    assert!(crumbkit::RenderCall::render(&missing, &mut flare).is_err());
}

/// The arguments that `/bin/sh -c line` passes to `flare`, which is a stub
/// in a fresh directory that prints each argument followed by a NUL, and
/// the names of the files the line made in that directory.
#[cfg(unix)]
#[expect(
    clippy::disallowed_methods,
    reason = "the test writes a stub program and runs the grant line through a shell, as an owner would paste it"
)]
fn run_in_shell(line: &str, name: &str) -> (Vec<String>, Vec<String>) {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = std::env::temp_dir().join(format!(
        "flare-requests-{name}-{}-{}",
        std::process::id(),
        line.len()
    ));
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let stub = bin.join("flare");
    std::fs::write(&stub, "#!/bin/sh\nprintf '%s\\0' \"$@\"\n").unwrap();
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
    let ran = std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(line)
        .current_dir(&dir)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .output()
        .unwrap();
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|file| file != "bin")
        .collect();
    files.sort();
    std::fs::remove_dir_all(&dir).unwrap();
    let printed = String::from_utf8(ran.stdout).unwrap();
    let arguments = printed
        .strip_suffix('\0')
        .unwrap_or(&printed)
        .split('\0')
        .map(str::to_owned)
        .collect();
    (arguments, files)
}

/// Requesters whose grant lines the shell tests read back, each with a name
/// for a failure message. Addresses are stored in lower case.
const REQUESTERS: [(&str, &str); 6] = [
    ("plain", "sam@example.org"),
    ("username", "sam.lee"),
    ("backtick", "a`>pwned`|x@x.example"),
    ("quote", "o'brien$(>pwned)@x.example"),
    ("backslash", "a\\';echo>pwned;#@x.example"),
    ("hyphens", "--everyone@x.example"),
];

#[cfg(unix)]
#[test]
fn each_printed_grant_line_grants_exactly_its_requester_through_a_shell_and_flares_own_parser() {
    use crate::cli::{Cli, Verb};
    use clap::{CommandFactory as _, Parser as _};
    use crumbkit::Row as _;
    for (name, requester) in REQUESTERS {
        let row = super::row(
            sent(SHARE, requester),
            "https://flare.example",
            asked(),
            &mut Cli::command(),
        )
        .unwrap();
        let children = super::RequestRow::CHILDREN.expect("child lines");
        let lines = children.lines_for(&row);
        assert_eq!(lines.len(), 1, "{name}: {lines:?}");
        let (arguments, files) = run_in_shell(&lines[0], name);
        assert!(files.is_empty(), "{name}: {} made {files:?}", lines[0]);
        let parsed = Cli::try_parse_from(std::iter::once("flare".to_owned()).chain(arguments))
            .unwrap_or_else(|error| panic!("{name}: {} does not parse: {error}", lines[0]));
        let Verb::Grant(grant) = parsed.command else {
            panic!("{name}: {} is not flare grant", lines[0]);
        };
        assert_eq!(grant.id, SHARE, "{name}");
        assert_eq!(
            grant.with,
            vec![requester.to_owned()],
            "{name}: {}",
            lines[0]
        );
        assert!(grant.re.is_empty(), "{name}: {}", lines[0]);
    }
}

#[cfg(unix)]
#[test]
fn each_printed_grant_line_is_one_word_for_each_value_in_sh_bash_zsh_and_fish() {
    use clap::CommandFactory as _;
    use crumbkit::Row as _;
    let mut lines = Vec::new();
    for (_, requester) in REQUESTERS {
        let row = super::row(
            sent(SHARE, requester),
            "https://flare.example",
            asked(),
            &mut crate::cli::Cli::command(),
        )
        .unwrap();
        let children = super::RequestRow::CHILDREN.expect("child lines");
        let mut printed = children.lines_for(&row);
        assert_eq!(printed.len(), 1, "{requester}: {printed:?}");
        // A value that starts with a hyphen is joined to its option, so
        // that flare's parser cannot read it as an option of its own.
        let words = if requester.starts_with('-') {
            vec![
                "flare".to_owned(),
                "grant".to_owned(),
                SHARE.to_owned(),
                format!("--with={requester}"),
            ]
        } else {
            ["flare", "grant", SHARE, "--with", requester]
                .map(str::to_owned)
                .to_vec()
        };
        lines.push((printed.remove(0), words));
    }
    let words: Vec<Vec<&str>> = lines
        .iter()
        .map(|(_, words)| words.iter().map(String::as_str).collect())
        .collect();
    let cases: Vec<(&str, &[&str])> = lines
        .iter()
        .zip(&words)
        .map(|((line, _), words)| (line.as_str(), words.as_slice()))
        .collect();
    crumbkit_test::check_shell_words(&cases);
}

#[test]
fn no_grant_command_is_built_from_a_request_that_names_more_than_one_flare_and_one_person() {
    use clap::CommandFactory as _;
    let mut flare = crate::cli::Cli::command();
    for (share, requester) in [
        (SHARE, "everyone,a@corp.example"),
        (SHARE, "team:x,a@corp.example"),
        (SHARE, "{a,b}|>pwned;x${ifs}@x.example"),
        (SHARE, "everyone"),
        (SHARE, "team:design"),
        (SHARE, "--everyone"),
        (SHARE, ""),
        ("--everyone", "sam@example.org"),
        ("", "sam@example.org"),
    ] {
        let row = super::row(
            sent(share, requester),
            "https://flare.example",
            asked(),
            &mut flare,
        );
        assert!(
            matches!(row, Err(Failed::Sharing(SharingFailed::BadAnswer { .. }))),
            "{share:?} {requester:?}: {row:?}"
        );
    }
}
