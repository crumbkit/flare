use super::{Snapshot, Var};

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
    assert_eq!(Snapshot::with_var(Var::Board, "").get(Var::Board), None);
    assert_eq!(
        Snapshot::with_var(Var::Board, "/bin/board")
            .get(Var::Board)
            .and_then(|value| value.to_str()),
        Some("/bin/board")
    );
}
