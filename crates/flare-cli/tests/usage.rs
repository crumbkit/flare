//! End-to-end tests of the `flare` command's usage log (crumbkit's KIT-8,
//! KIT-USE-1 and KIT-USE-2). Each test runs the built binary with a cleared
//! environment and a home of its own, and reads the lines that the runs
//! appended to `flare/usage.jsonl` in that home's state directory.
#![cfg(test)]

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

use clap::CommandFactory as _;
use flare_cli::{Cli, TOOL};
use run::{Home, Ran};
use std::path::{Path, PathBuf};

/// The word that each test plants in a value, so a log that holds it holds
/// a value that the caller typed.
const PLANTED: &str = "PLANTED";

/// The path of flare's usage log in `home`.
fn log(home: &Home) -> PathBuf {
    home.state().join("flare").join("usage.jsonl")
}

/// Each line of flare's usage log in `home`, parsed.
fn lines(home: &Home) -> Vec<serde_json::Value> {
    std::fs::read_to_string(log(home))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// Runs flare with `args` and the variables `vars` in `dir`, to its end.
fn run_in(home: &Home, dir: &Path, vars: &[(&str, &str)], args: &[&str]) -> Ran {
    let mut command = home.command(args);
    command.current_dir(dir).envs(vars.iter().copied());
    #[expect(clippy::disallowed_methods, reason = "the tests run the built binary")]
    let output = command.output().unwrap();
    Ran::from(output)
}

#[test]
fn one_run_appends_exactly_one_line() {
    let home = Home::new();
    home.run(&["commands", "list"]).assert_ok();
    let lines = lines(&home);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0]["command"], "commands list");
    assert_eq!(lines[0]["exit"], 0);
}

#[test]
fn a_command_line_that_parsing_refuses_still_appends_its_line() {
    let home = Home::new();
    home.run(&["commands", "list", "--no-such-flag"])
        .assert_refused_naming("--no-such-flag");
    let lines = lines(&home);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0]["exit"], 2);
}

#[test]
fn each_self_command_that_reads_the_log_exits_with_0() {
    let home = Home::new();
    home.run(&["commands", "list"]).assert_ok();
    for path in [
        &["self", "usage"][..],
        &["self", "figures", "list"][..],
        &["self", "runs", "list"][..],
        &["self", "runs", "export"][..],
    ] {
        let mut args = path.to_vec();
        args.extend(["--json", "--no-input"]);
        home.run(&args).assert_ok();
    }
}

/// Runs flare with `args` and `--json --full --no-input` in `home`, and
/// returns the rows of the document it prints.
fn rows(home: &Home, args: &[&str]) -> Vec<serde_json::Value> {
    let mut all = args.to_vec();
    all.extend(["--json", "--full", "--no-input"]);
    let ran = home.run(&all);
    ran.assert_ok();
    let document: serde_json::Value = serde_json::from_str(&ran.stdout).unwrap();
    document["data"].as_array().unwrap().clone()
}

#[test]
fn self_figures_list_and_self_runs_list_read_back_the_runs_in_the_log() {
    let home = Home::new();
    home.run(&["commands", "list"]).assert_ok();
    home.run(&["commands", "list"]).assert_ok();
    home.run(&["schemas", "list"]).assert_ok();
    let figures: Vec<(String, u64)> = rows(&home, &["self", "figures", "list"])
        .iter()
        .map(|row| {
            (
                row["command"].as_str().unwrap().to_owned(),
                row["runs"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        figures,
        [
            ("commands list".to_owned(), 2),
            ("schemas list".to_owned(), 1)
        ]
    );
    let runs: Vec<String> = rows(&home, &["self", "runs", "list", "--all"])
        .iter()
        .take(3)
        .map(|row| row["command"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(runs, ["commands list", "commands list", "schemas list"]);
}

/// The three `self` reports that print a list, each with the noun of its
/// count line. crumbkit's one-screen check skips their examples, which
/// read the last 7 days by the real clock, so these tests check their
/// count line against a fresh log.
const REPORTS: [(&[&str], &str); 3] = [
    (&["self", "usage"], "findings"),
    (&["self", "figures", "list"], "commands"),
    (&["self", "runs", "list"], "runs"),
];

/// Returns a home whose usage log holds runs of three commands, two of
/// which fail with a usage error, so each report has at least two rows.
fn with_runs() -> Home {
    let home = Home::new();
    home.run(&["commands", "list"]).assert_ok();
    home.run(&["schemas", "list"]).assert_ok();
    let _ = home.run(&["no-such-command"]);
    let _ = home.run(&["metrics", "--no-such-flag"]);
    home
}

/// Runs the report `words` with `extra` in `home` and returns what it printed.
fn report(home: &Home, words: &[&str], extra: &[&str]) -> Ran {
    let args: Vec<&str> = words.iter().chain(extra).copied().collect();
    let ran = home.run(&args);
    ran.assert_ok();
    ran
}

#[test]
fn each_self_report_that_leaves_rows_out_says_how_many_and_names_the_command_for_the_rest() {
    let home = with_runs();
    for (words, noun) in REPORTS {
        let ran = report(&home, words, &["--limit", "1"]);
        let line = ran.stderr.lines().next().unwrap_or_default();
        let command = words.join(" ");
        let end = format!(" {noun}; `flare {command} --all` prints every one");
        assert!(
            line.starts_with("1 of ") && line.ends_with(&end),
            "flare {command} --limit 1 printed {line:?}"
        );
    }
}

#[test]
fn each_self_report_with_all_prints_more_rows_than_one_and_no_count_line() {
    let home = with_runs();
    for (words, _) in REPORTS {
        let one = report(&home, words, &["--limit", "1"]);
        let all = report(&home, words, &["--all"]);
        let command = words.join(" ");
        assert!(
            all.stdout.lines().count() > one.stdout.lines().count(),
            "flare {command} --all printed {:?}",
            all.stdout
        );
        assert!(
            !all.stderr.contains("prints every one"),
            "flare {command} --all printed {:?}",
            all.stderr
        );
    }
}

#[test]
fn flare_usage_log_off_writes_no_line_and_creates_no_directory() {
    let home = Home::new();
    run_in(
        &home,
        home.path(),
        &[("FLARE_USAGE_LOG", "off")],
        &["commands", "list"],
    )
    .assert_ok();
    assert!(
        !home.state().join("flare").exists(),
        "FLARE_USAGE_LOG=off left a directory"
    );
}

#[test]
fn the_off_values_are_read_in_any_letter_case_and_an_empty_value_leaves_the_log_on() {
    for (value, on) in [
        ("", true),
        ("1", true),
        ("ON", true),
        ("True", true),
        ("yes", true),
        ("off", false),
        ("OFF", false),
        ("0", false),
        ("no", false),
    ] {
        let home = Home::new();
        run_in(
            &home,
            home.path(),
            &[("FLARE_USAGE_LOG", value)],
            &["commands", "list"],
        )
        .assert_ok();
        assert_eq!(log(&home).exists(), on, "FLARE_USAGE_LOG={value:?}");
    }
}

#[test]
fn crumbkit_usage_log_no_longer_turns_flares_log_off() {
    let home = Home::new();
    run_in(
        &home,
        home.path(),
        &[("CRUMBKIT_USAGE_LOG", "off")],
        &["commands", "list"],
    )
    .assert_ok();
    assert_eq!(lines(&home).len(), 1);
}

#[test]
fn the_help_of_self_usage_names_the_log_file_and_flares_own_variable() {
    let home = Home::new();
    let ran = home.run(&["self", "usage", "--help"]);
    ran.assert_ok();
    assert!(ran.stdout.contains("usage.jsonl"), "{}", ran.stdout);
    assert!(ran.stdout.contains("FLARE_USAGE_LOG"), "{}", ran.stdout);
    assert!(
        !ran.stdout.to_lowercase().contains("crumbkit"),
        "{}",
        ran.stdout
    );
}

#[test]
fn flare_mounts_each_command_of_crumbkit_at_its_fixed_path() {
    crumbkit_test::check_mounts(&Cli::command(), &TOOL);
}

/// The variables that each run of the PLANTED tests sets, each holding
/// `PLANTED`: one that nothing reads, the trace state, a program name that
/// the log refuses because it is not lower case, a malformed trace parent,
/// and the keychain and opener programs, which flare reads. The log copies an
/// environment value into a line on purpose only in three fields:
/// `program`, from a valid `FLARE_PROGRAM`, and `trace` and `parent`, from a
/// valid `TRACEPARENT`. Each value here is invalid for those fields or read
/// by no field, so none may reach the log. `FLARE_USAGE_LOG` is left out,
/// because a value other than an on value turns the log off.
const PLANTED_VARIABLES: [(&str, &str); 6] = [
    ("FLARE_TEST_UNRELATED", PLANTED),
    ("TRACESTATE", "vendor=PLANTED"),
    ("FLARE_PROGRAM", PLANTED),
    ("TRACEPARENT", "00-PLANTED-PLANTED-01"),
    ("FLARE_KEYCHAIN", "/PLANTED/keychain"),
    ("FLARE_OPENER", "/PLANTED/opener"),
];

/// A command of flare's tree: the words that run it, the long name of each
/// of its flags that takes a value, and how many positional arguments it
/// takes.
#[derive(Debug)]
struct Node {
    path: Vec<String>,
    value_flags: Vec<String>,
    positionals: usize,
    leaf: bool,
}

/// Every command of flare's tree below the root, the root included, in the
/// order of the tree. The flags that every subcommand takes, such as
/// `--fields`, count as each leaf's own.
fn tree() -> Vec<Node> {
    fn walk(command: &clap::Command, path: &mut Vec<String>, nodes: &mut Vec<Node>) {
        let leaf = !command.has_subcommands();
        nodes.push(Node {
            path: path.clone(),
            value_flags: command
                .get_arguments()
                .filter(|arg| !arg.is_positional() && arg.get_action().takes_values())
                .filter_map(|arg| arg.get_long().map(|long| format!("--{long}")))
                .collect(),
            positionals: command.get_positionals().count(),
            leaf,
        });
        for sub in command.get_subcommands() {
            if sub.get_name() == "help" {
                continue;
            }
            path.push(sub.get_name().to_owned());
            walk(sub, path, nodes);
            path.pop();
        }
    }
    let mut command = Cli::command();
    command.build();
    let mut nodes = Vec::new();
    walk(&command, &mut Vec::new(), &mut nodes);
    nodes
}

/// Runs each command line of `runs` with the PLANTED variables, in a fresh
/// folder named `PLANTED` in its own home, so a log that copied the working
/// folder would hold `PLANTED`, and asserts that each run left exactly one
/// line and that no line holds `PLANTED`.
fn assert_no_planted_value_reaches_the_log(runs: &[Vec<String>]) {
    let home = Home::new();
    let dir = home.path().join(PLANTED);
    std::fs::create_dir(&dir).unwrap();
    for args in runs {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        run_in(&home, &dir, &PLANTED_VARIABLES, &args);
    }
    let log = std::fs::read_to_string(log(&home)).unwrap();
    assert_eq!(log.lines().count(), runs.len(), "{runs:?}\n{log}");
    assert!(
        !log.contains(PLANTED),
        "the usage log holds a value that the caller typed:\n{log}"
    );
}

/// The words of `node`, followed by `more`.
fn words(node: &Node, more: &[&str]) -> Vec<String> {
    node.path
        .iter()
        .cloned()
        .chain(more.iter().map(|word| (*word).to_owned()))
        .collect()
}

#[test]
fn no_value_flag_of_any_command_writes_its_planted_value_to_the_log() {
    let nodes = tree();
    let pairs: Vec<(&Node, &String)> = nodes
        .iter()
        .filter(|node| node.leaf)
        .flat_map(|node| node.value_flags.iter().map(move |flag| (node, flag)))
        .collect();
    for (path, flag) in [
        ("serve", "--config"),
        ("share", "--with"),
        ("comment", "--body"),
        ("teams list", "--fields"),
        ("self figures list", "--since"),
        ("self runs list", "--exclude-program"),
        ("self runs export", "--log"),
    ] {
        assert!(
            pairs
                .iter()
                .any(|(node, f)| node.path.join(" ") == path && *f == flag),
            "{path} {flag} is missing from the command tree"
        );
    }
    let runs: Vec<Vec<String>> = pairs
        .iter()
        .map(|(node, flag)| words(node, &[&format!("{flag}={PLANTED}")]))
        .collect();
    assert_no_planted_value_reaches_the_log(&runs);
}

#[test]
fn no_positional_word_unknown_command_or_unknown_flag_reaches_the_log() {
    let nodes = tree();
    let mut runs = Vec::new();
    for node in &nodes {
        if node.leaf {
            if node.positionals > 0 {
                runs.push(words(node, &vec![PLANTED; node.positionals]));
            }
            runs.push(words(node, &["--PLANTED"]));
            runs.push(words(node, &["--PLANTED=PLANTED"]));
        } else {
            runs.push(words(node, &[PLANTED]));
        }
    }
    assert!(
        runs.iter().any(|run| run == &["self", "runs", PLANTED]),
        "an unknown command below `self runs` is planted: {runs:?}"
    );
    assert_no_planted_value_reaches_the_log(&runs);
}

#[test]
fn no_file_path_that_the_caller_typed_reaches_the_log() {
    let home = Home::new();
    let planted = home.path().join(PLANTED);
    std::fs::create_dir(&planted).unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/examples");
    for name in ["review.md", "flare.log"] {
        let text = std::fs::read_to_string(fixtures.join(name)).unwrap();
        run::write(&planted.join(name), &text);
    }
    let path = |name: &str| planted.join(name).to_str().unwrap().to_owned();
    let runs: Vec<Vec<String>> = vec![
        vec!["share".into(), path("review.md"), "--dry-run".into()],
        vec![
            "share".into(),
            path("review.md"),
            "--dry-run".into(),
            format!("--out={}", path("review.html")),
        ],
        vec!["metrics".into(), path("flare.log")],
        vec!["serve".into(), "--config".into(), path("config.json")],
        vec![
            "comment".into(),
            PLANTED.into(),
            "--body-file".into(),
            path("body.txt"),
        ],
        vec![
            "skills".into(),
            "install".into(),
            format!("--dir={}", path("skills")),
        ],
        vec![
            "self".into(),
            "runs".into(),
            "export".into(),
            format!("--log={}", path("usage.jsonl")),
        ],
    ];
    assert_no_planted_value_reaches_the_log(&runs);
}

/// The person that a sign-out names, whose address holds `PLANTED`.
const PLANTED_PERSON: &str = "PLANTED@content.example";

#[test]
fn the_person_that_people_sign_out_names_and_its_confirmation_never_reach_the_log() {
    let home = Home::new();
    let secret = home.path().join("client_secret");
    run::write(&secret, "secret");
    let config = home.write_config(&format!(
        r#"{{"hosted":{{"origin":"https://flare.content.example","listen":"127.0.0.1:8080","stores":{{"region":"us-east-1","table":"flare-unread","bucket":"flare-unread"}}}},"oidc":{{"issuer":"https://issuer.content.example","client_id":"flare","client_secret_file":"{secret}","admit":{{"domain":"content.example"}}}}}}"#,
        secret = secret.display(),
    ));
    let config = config.to_str().unwrap();
    // Without --yes and with no terminal, the command reads the site and
    // the person, builds the confirmation that names them, and stops
    // because no person can answer it.
    let asked = home.run(&["people", "sign-out", PLANTED_PERSON, "--config", config]);
    asked.assert_failed("flare::confirmation::needs_yes");
    // With --yes it goes on to the stores, which do not answer here.
    let silent = [
        ("AWS_ENDPOINT_URL_DYNAMODB", "http://127.0.0.1:9"),
        ("AWS_ENDPOINT_URL_S3", "http://127.0.0.1:9"),
        ("AWS_ACCESS_KEY_ID", "PLANTEDKEY"),
        ("AWS_SECRET_ACCESS_KEY", "PLANTEDSECRET"),
        ("AWS_MAX_ATTEMPTS", "1"),
    ];
    let args = [
        "people",
        "sign-out",
        PLANTED_PERSON,
        "--config",
        config,
        "--yes",
    ];
    run_in(&home, home.path(), &silent, &args).assert_failed("flare::stores::unavailable");
    let log = std::fs::read_to_string(log(&home)).unwrap();
    assert_eq!(log.lines().count(), 2, "{log}");
    for held in [PLANTED, "content.example", "End every session"] {
        assert!(!log.contains(held), "the usage log holds {held}:\n{log}");
    }
}
