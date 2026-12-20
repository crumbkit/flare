use super::{Snapshot, Var};
use std::ffi::OsStr;
use std::process::Command;

/// docs/environment.md, which lists the variables.
const PAGE: &str = include_str!("../../../../docs/environment.md");

/// The variables in the first column of the page's tables.
fn listed() -> Vec<&'static str> {
    PAGE.lines()
        .filter_map(|line| line.strip_prefix("| `"))
        .filter_map(|rest| rest.split_once('`').map(|(name, _)| name))
        .collect()
}

#[test]
fn the_environment_page_lists_every_variable_the_command_reads_and_no_other() {
    let read: Vec<&str> = Var::ALL.iter().map(|var| var.name()).collect();
    let built = ["FLARE_BUILD_DEFAULT_SERVER", "FLARE_REQUIRE_UI"];
    let mut expected: Vec<&str> = read.iter().chain(built.iter()).copied().collect();
    let mut listed = listed();
    expected.sort_unstable();
    listed.sort_unstable();
    assert_eq!(listed, expected);
}

#[test]
fn an_empty_variable_counts_as_unset() {
    assert_eq!(Snapshot::with_var(Var::Opener, "").get(Var::Opener), None);
    assert_eq!(
        Snapshot::with_var(Var::Opener, "/bin/opener")
            .get(Var::Opener)
            .and_then(|value| value.to_str()),
        Some("/bin/opener")
    );
}

#[test]
fn a_configured_program_gets_exactly_the_snapshots_variables() {
    let env = Snapshot::with_var(Var::Home, "/home/ana");
    #[expect(
        clippy::disallowed_methods,
        reason = "the test builds a command to read its variables and never starts it"
    )]
    let mut command = Command::new("true");
    command.env("STRAY", "1");
    env.hand_to(&mut command);
    let given: Vec<(&OsStr, Option<&OsStr>)> = command.get_envs().collect();
    assert_eq!(given, [(OsStr::new("HOME"), Some(OsStr::new("/home/ana")))]);
}
