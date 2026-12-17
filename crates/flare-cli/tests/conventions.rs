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

/// flare's opt-outs from crumbkit's conventions, which every check reads.
/// The tool record declares the root verbs `serve`, `open`, `publish`,
/// `bind`, `login`, `logout`, `share`, `grant`, `shares`, `activity`,
/// `comments`, `comment`, `reply`, `comment-edit`, `comment-delete`, `search`
/// and `metrics` with their reason, so they need no opt-out here. `show` is crumbkit's
/// built-in verb.
const ALLOW: &[Allow] = &[
    Allow::new(
        Rule::ShowIds,
        "show",
        "flare show prints the whole Markdown of one version, up to 256 KiB, and --version names a version of one share, so it takes one id",
    ),
    Allow::new(
        Rule::RowsWhole,
        "serve",
        "The hosted serve document leaves out the board field, because a hosted site does not use a board.",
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
    "It prints the 6,406-byte skill.",
)]);

/// The budgets of flare's `-h` pages: crumbkit's default for every page
/// but the root's, which lists 21 verbs and 7 groups.
const BUDGETS: Budgets = Budgets::new().root(
    2_100,
    "The root lists 21 verbs, five of them the comment commands, and 7 groups, and each needs a line.",
);

/// Everything the checks read, which `conventions!` expands to one test for
/// each check. `usage`, `install`, `check` and `print` are the verbs that
/// `self usage` and `skills` add under a resource, and `create`, `add`,
/// `remove`, `transfer` and `delete` are the ones `teams` adds. `sweep` is
/// the verb that `files` adds, and `forget` the one `recipients` adds.
const SUITE: Suite<'_> = Suite::new(|| (Cli::command(), TOOL))
    .allow(ALLOW)
    .verbs(&[
        "serve", "open", "publish", "bind", "login", "logout", "share", "grant", "shares",
        "activity", "comments", "comment", "reply", "comment-edit", "comment-delete", "search",
        "metrics", "usage", "install", "check", "print", "revoke", "grants", "requests", "create", "add",
        "remove", "transfer", "delete", "sweep", "forget",
    ])
    .examples(EXAMPLES)
    .budgets(BUDGETS)
    .path_budgets(PATHS)
    .skip(
        Check::Recoveries,
        "The recovery of server::not_running is `flare serve`, which does not exit, the other recoveries need a scratch board, and the sharing commands' recoveries need a flare server; tests/open.rs, tests/serve.rs and tests/sharing.rs assert each failure and the command its recovery names.",
    )
    .skip(
        Check::Twins,
        "Each refusal needs a scratch board or a running server, so tests/pages.rs, tests/serve.rs, tests/open.rs and tests/sharing.rs pair each refused command line with its admitted twin.",
    );

crumbkit_test::conventions!(SUITE);
