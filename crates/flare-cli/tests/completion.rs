//! `flare completion print`, which prints the registration script of a
//! shell's completion and writes no file, and the completion requests that
//! the script sends back to `flare`.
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
use flare_cli::Cli;
use run::{Home, Ran};

/// The names of every command at flare's root.
fn root_verbs() -> Vec<String> {
    Cli::command()
        .get_subcommands()
        .filter(|command| !command.is_hide_set() && command.get_name() != "help")
        .map(|command| command.get_name().to_owned())
        .collect()
}

/// The answer to fish's completion request for the words after `flare`.
fn completing(home: &Home, words: &[&str]) -> Ran {
    let mut args = vec!["--", "flare"];
    args.extend_from_slice(words);
    #[expect(clippy::disallowed_methods, reason = "the tests run the built binary")]
    let output = home
        .command(&args)
        .env("COMPLETE", "fish")
        .output()
        .unwrap();
    Ran::from(output)
}

#[test]
fn completion_print_names_every_verb() {
    let home = Home::new();
    let script = home.run(&["completion", "print", "--shell", "fish"]);
    script.assert_ok();
    assert!(script.stdout.contains("COMPLETE=fish"), "{}", script.all());
    assert!(script.stdout.contains("flare"), "{}", script.all());
    // The script asks flare for the candidates, and flare names every verb.
    let answer = completing(&home, &[""]);
    answer.assert_ok();
    let offered: Vec<&str> = answer
        .stdout
        .lines()
        .map(|line| line.split('\t').next().unwrap_or_default())
        .collect();
    let verbs = root_verbs();
    assert!(verbs.contains(&"completion".to_owned()), "{verbs:?}");
    for verb in verbs {
        assert!(offered.contains(&verb.as_str()), "{verb}: {}", answer.all());
    }
    // A completion request writes no usage log line.
    assert_eq!(home.usage_lines(), 1, "only the print run logs");
}

#[test]
fn completion_print_without_a_shell_and_without_shell_set_names_the_flag() {
    let home = Home::new();
    // The run helper clears the environment, so SHELL is unset.
    let unset = home.run(&["completion", "print"]);
    unset.assert_failed("flare::shell::unset");
    assert!(unset.all().contains("--shell"), "{}", unset.all());
    // The twin: SHELL names the shell.
    #[expect(clippy::disallowed_methods, reason = "the tests run the built binary")]
    let output = home
        .command(&["completion", "print"])
        .env("SHELL", "/bin/zsh")
        .output()
        .unwrap();
    let from_shell = Ran::from(output);
    from_shell.assert_ok();
    assert!(
        from_shell.stdout.contains("compdef"),
        "{}",
        from_shell.all()
    );
}

#[test]
fn completion_print_writes_no_file() {
    let home = Home::new();
    home.run(&["completion", "print", "--shell", "zsh"])
        .assert_ok();
    home.run(&["completion", "print", "--shell", "bash"])
        .assert_ok();
    home.run(&["completion", "print", "--shell", "fish"])
        .assert_ok();
    let written: Vec<_> = std::fs::read_dir(home.path().join("home"))
        .unwrap()
        .collect();
    assert!(written.is_empty(), "{written:?}");
    let config: Vec<_> = std::fs::read_dir(home.config()).unwrap().collect();
    assert!(config.is_empty(), "{config:?}");
}
