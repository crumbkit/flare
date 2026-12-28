//! Plan test 16, conformance: the `flare` command's tree, tool record and
//! failure codes against crumbkit's conventions with crumbkit-test (CLI-6).
//!
//! They live in an integration test so the checks that read help pages can
//! run the built binary. `SNAPSHOTS=overwrite cargo nextest run -p
//! flare-cli --test conventions` writes and rewrites the golden files.
#![cfg(test)]

use clap::CommandFactory as _;
use crumbkit::Code;
use crumbkit_test::{
    Allow, Budget, Budgets, Check, Examples, Failing, PathBudgets, Recoveries, Rule, Suite,
    Unprovoked,
};
use flare_cli::{CODES, Cli, TOOL};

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
        Rule::ProseCommand,
        "shares",
        "With no saved login, flare knows no server address, and a terminal step cannot hold a placeholder, so the hint names flare login for a person to run with their server's address.",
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
    "It prints the 6,165-byte skill.",
)]);

/// The budgets of flare's `-h` pages: crumbkit's default for every page
/// but the root's, which lists 18 verbs and 9 groups.
const BUDGETS: Budgets = Budgets::new().root(
    2_100,
    "The root lists 18 verbs, five of them the comment commands, and 9 groups, and each needs a line.",
);

/// The command lines that fail without a flare server, which start the
/// recovery check's chains. Each runs with fresh XDG directories, so no
/// login is saved, and in a fresh copy of tests/fixtures/examples, or in
/// [`IMAGES`] for the image codes.
const STARTS: &[Failing<'_>] = &[
    Failing::new(code("flare::login::needed"), &["shares"]),
    Failing::new(code("flare::login::invalid_server"), &["login", "notaurl"]),
    Failing::new(
        code("flare::login::invalid_label"),
        &["login", "https://flare.example.org", "--label", ""],
    ),
    Failing::new(
        code("flare::files::unreadable"),
        &["share", "missing.md", "--dry-run"],
    ),
    Failing::new(
        code("flare::files::unknown_format"),
        &["share", "flare.log", "--dry-run"],
    ),
    Failing::new(
        code("flare::files::same_file"),
        &["share", "review.md", "--dry-run", "--out", "review.md"],
    ),
    Failing::new(
        code("flare::files::unwritable"),
        &[
            "share",
            "review.md",
            "--dry-run",
            "--out",
            "missing/review.html",
        ],
    ),
    Failing::new(
        code("flare::images::missing"),
        &["share", "missing.md", "--dry-run"],
    )
    .dir(IMAGES),
    Failing::new(
        code("flare::images::outside_folder"),
        &["share", "notes/outside.md", "--dry-run"],
    )
    .dir(IMAGES),
    Failing::new(
        code("flare::images::bad_path"),
        &["share", "spaced.md", "--dry-run"],
    )
    .dir(IMAGES),
    Failing::new(
        code("flare::images::too_many"),
        &["share", "many.md", "--dry-run"],
    )
    .dir(IMAGES),
    Failing::new(
        code("flare::images::format_refused"),
        &["share", "text.md", "--dry-run"],
    )
    .dir(IMAGES),
    Failing::new(
        code("flare::metrics::unreadable"),
        &["metrics", "missing.log"],
    ),
    Failing::new(
        code("flare::config::unreadable"),
        &["serve", "--config", "missing.json"],
    ),
    Failing::new(
        code("flare::config::invalid"),
        &["serve", "--config", "review.md"],
    ),
];

/// The invented Markdown files whose images the dry runs of `flare share`
/// refuse. Their image paths point at no file, at a file outside the
/// document's folder or at a text file, one path holds a space, and one
/// document shows eleven images. A dry run writes nothing.
const IMAGES: &str = "tests/fixtures/images";

/// The reason for each image code that only the server's decoding or its
/// checks of a request provoke.
const IMAGE_ANSWER: &str = "Only a flare server's answer carries it, because only the server decodes an image and reads the request's form, and the suite runs no server.";

/// The reason for each image code that only an image larger than a fixture
/// should be provokes.
const IMAGE_SIZE: &str =
    "Only an image file of more than 4 MiB provokes it, and the suite keeps no fixture that large.";

/// The reason for each area whose codes only a flare server's answer
/// carries.
const ANSWER: &str = "Only a flare server's answer carries it, and the suite runs no server.";

/// The reason for each area whose codes only a running or starting
/// `flare serve` writes.
const HOSTED: &str = "Only flare serve, its stores or its identity provider provoke it, and the suite starts no server.";

/// flare's declared codes that no command line provokes without a flare
/// server, a Keychain, a browser or a failing system call.
const UNPROVOKED: &[Unprovoked<'_>] = &[
    Unprovoked::area("flare", "activity", ANSWER),
    Unprovoked::area("flare", "comments", ANSWER),
    Unprovoked::area("flare", "creators", ANSWER),
    Unprovoked::area("flare", "cursors", ANSWER),
    Unprovoked::area("flare", "grants", ANSWER),
    Unprovoked::area("flare", "html", ANSWER),
    Unprovoked::area("flare", "inbox", ANSWER),
    Unprovoked::area("flare", "markers", ANSWER),
    Unprovoked::area("flare", "recipients", ANSWER),
    Unprovoked::area("flare", "requests", ANSWER),
    Unprovoked::area("flare", "responses", ANSWER),
    Unprovoked::area("flare", "search", ANSWER),
    Unprovoked::area("flare", "shares", ANSWER),
    Unprovoked::area("flare", "suggestions", ANSWER),
    Unprovoked::area(
        "flare",
        "teams",
        "Only a flare server's answer, or a flare serve that starts with a teams document, provokes it, and the suite runs no server.",
    ),
    Unprovoked::area("flare", "tokens", ANSWER),
    Unprovoked::area("flare", "versions", ANSWER),
    Unprovoked::new(code("flare::images::too_large"), IMAGE_SIZE),
    Unprovoked::new(code("flare::images::body_too_large"), IMAGE_SIZE),
    Unprovoked::new(code("flare::images::duplicate"), IMAGE_ANSWER),
    Unprovoked::new(code("flare::images::unused"), IMAGE_ANSWER),
    Unprovoked::new(code("flare::images::unreadable"), IMAGE_ANSWER),
    Unprovoked::new(code("flare::images::not_an_image"), IMAGE_ANSWER),
    Unprovoked::new(code("flare::images::too_many_pixels"), IMAGE_ANSWER),
    Unprovoked::area("flare", "server", HOSTED),
    Unprovoked::area("flare", "oidc", HOSTED),
    Unprovoked::area("flare", "proxy", HOSTED),
    Unprovoked::area("flare", "pages", HOSTED),
    Unprovoked::area("flare", "stores", HOSTED),
    Unprovoked::area("flare", "people", HOSTED),
    Unprovoked::new(code("flare::config::identity_changed"), HOSTED),
    Unprovoked::new(code("flare::config::teams_changed"), HOSTED),
    Unprovoked::area(
        "flare",
        "state",
        "Only another flare command that holds a state file's lock, or a state file that the operating system refuses, provokes it.",
    ),
    Unprovoked::area(
        "flare",
        "system",
        "Only an operating system that refuses a socket, a thread or random bytes provokes it.",
    ),
    Unprovoked::area(
        "flare",
        "keychain",
        "Only a Keychain that refuses a read or a write provokes it, and the suite touches no Keychain.",
    ),
    Unprovoked::area(
        "flare",
        "network",
        "Only a flare login against a server that cannot be reached or answers badly provokes it, and that login opens a browser or runs a token command first.",
    ),
    Unprovoked::area(
        "flare",
        "opener",
        "Only a flare login whose browser opener fails provokes it, and that login needs a reachable server.",
    ),
    Unprovoked::new(
        code("flare::login::failed"),
        "Only a flare login that a server refuses provokes it, and the suite runs no server.",
    ),
    Unprovoked::new(
        code("flare::login::token_command_failed"),
        "Only a token command against a reachable server provokes it.",
    ),
    Unprovoked::new(
        code("flare::login::token_command_timeout"),
        "Only a token command against a reachable server provokes it.",
    ),
    Unprovoked::new(
        code("flare::login::token_command_output"),
        "Only a token command against a reachable server provokes it.",
    ),
];

/// Returns the code of `spelling`.
const fn code(spelling: &'static str) -> Code<'static> {
    Code::from_spelling(spelling)
}

/// The settings of flare's recovery check.
const RECOVERIES: Recoveries<'_> = Recoveries::new(EXAMPLES, CODES)
    .starts(STARTS)
    .unprovoked(UNPROVOKED);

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
    .recoveries(RECOVERIES)
    .skip(
        Check::Twins,
        "Each refusal needs a running server, so tests/serve.rs and tests/sharing.rs pair each refused command line with its admitted twin.",
    );

crumbkit_test::conventions!(SUITE);
