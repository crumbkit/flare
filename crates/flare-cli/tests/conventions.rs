//! Plan test 16, conformance: the `flare` command's tree, tool record and
//! failure codes against crumbkit's conventions with crumbkit-test (CLI-6).
//!
//! They live in an integration test so the checks that read help pages can
//! run the built binary. `SNAPSHOTS=overwrite cargo nextest run -p
//! flare-cli --test conventions` writes and rewrites the golden files.
#![cfg(test)]

use clap::CommandFactory as _;
use crumbkit_test::{Allow, Budget, Budgets, Check, Examples, PathBudgets, Rule, Suite};
use flare_cli::{Cli, TOOL};

/// The reason that the example checks skip the examples of `self usage`,
/// `self figures list` and `self runs list`.
const DAILY: &str = "The report reads the runs of the last 7 days by the real clock, so a fixed usage log falls out of its window; tests/usage.rs writes a fresh log and checks each report's count line.";

/// The reason that the example checks skip the examples of the list
/// commands that need a flare server.
const SERVER: &str = "Each example lists what a flare server holds, and the suite runs no server; tests/count_lines.rs checks the command's count line against a fake server.";

/// flare's opt-outs from crumbkit's conventions, which every check reads.
/// The tool record declares the root verbs `serve`, `login`, `logout`,
/// `share`, `grant`, `shares`, `activity`,
/// `comments`, `comment`, `reply`, `comment-edit`, `comment-delete`, `search`
/// and `metrics` with their reason, so they need no opt-out here. `show` is crumbkit's
/// built-in verb.
const ALLOW: &[Allow] = &[
    Allow::new(Rule::Examples, "self usage", DAILY),
    Allow::new(Rule::Examples, "self figures list", DAILY),
    Allow::new(Rule::Examples, "self runs list", DAILY),
    Allow::new(Rule::Examples, "grants", SERVER),
    Allow::new(Rule::Examples, "requests", SERVER),
    Allow::new(Rule::Examples, "teams list", SERVER),
    Allow::new(Rule::Examples, "recipients list", SERVER),
    Allow::new(Rule::Examples, "shares", SERVER),
    Allow::new(Rule::Examples, "activity", SERVER),
    Allow::new(Rule::Examples, "comments", SERVER),
    Allow::new(Rule::Examples, "search", SERVER),
    Allow::new(
        Rule::OneScreen,
        "teams delete",
        "teams delete reports the one team that the caller named, so it prints one row.",
    ),
    Allow::new(
        Rule::ShowIds,
        "show",
        "flare show prints the whole Markdown of one version, up to 256 KiB, and --version names a version of one share, so it takes one id",
    ),
    Allow::new(
        Rule::SharedExit,
        "search",
        "the query is the command line's one argument, so a query with an error is a refused command line, and exit code 2 keeps that meaning",
    ),
];

/// flare's built binary and the directory of its golden files. Each
/// example runs in a fresh copy of tests/fixtures/examples, which holds the
/// review.md that `flare share --dry-run` checks and the flare.log and
/// flare.log.1 that `flare metrics` reads.
const EXAMPLES: Examples<'_> = Examples::new(env!("CARGO_BIN_EXE_flare"), "tests/golden/examples")
    .fresh_dir("tests/fixtures/examples")
    .allow(ALLOW);

/// The budgets of the paths through flare's help: crumbkit's default for
/// every path but `flare skills print`.
const PATHS: PathBudgets<'_> = PathBudgets::new("tests/golden/examples").nodes(&[Budget::new(
    "skills print",
    9_500,
    "It prints the 6,014-byte skill.",
)]);

/// The budgets of flare's `-h` pages: crumbkit's default for every page
/// but the root's, which lists 18 verbs and 9 groups.
const BUDGETS: Budgets = Budgets::new().root(
    2_100,
    "The root lists 18 verbs, five of them the comment commands, and 9 groups, and each needs a line.",
);

/// Everything the checks read, which `conventions!` expands to one test for
/// each check. `usage`, `export`, `install`, `check` and `print` are the verbs that
/// `self usage`, `self runs export`, `skills` and `completion` add under a resource, and `create`, `add`,
/// `remove`, `transfer` and `delete` are the ones `teams` adds. `sweep` is
/// the verb that `files` adds, `forget` the one `recipients` adds, and
/// `sign-out` the one `people` adds.
const SUITE: Suite<'_> = Suite::new(|| (Cli::command(), TOOL))
    .allow(ALLOW)
    .verbs(&[
        "serve", "login", "logout", "share", "grant", "shares",
        "activity", "comments", "comment", "reply", "comment-edit", "comment-delete", "search",
        "metrics", "usage", "export", "install", "check", "print", "revoke", "grants", "requests", "create", "add",
        "remove", "transfer", "delete", "sweep", "forget", "sign-out",
    ])
    .examples(EXAMPLES)
    .budgets(BUDGETS)
    .path_budgets(PATHS)
    .skip(
        Check::Recoveries,
        "The sharing commands' recoveries need a flare server; tests/serve.rs and tests/sharing.rs assert each failure and the command its recovery names.",
    )
    .skip(
        Check::Twins,
        "Each refusal needs a running server, so tests/serve.rs and tests/sharing.rs pair each refused command line with its admitted twin.",
    );

crumbkit_test::conventions!(SUITE);
