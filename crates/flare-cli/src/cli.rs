//! `flare`'s command-line grammar and tool record.

pub(crate) mod comments;
mod completion;
mod files;
mod people;
mod recipients;
mod requests;
mod schemas;
mod search;
mod sharing;
mod skills;
mod teams;
mod values;

pub(crate) use comments::{
    CommentArgs, CommentDeleteArgs, CommentEditArgs, CommentsArgs, ReplyArgs,
};
pub(crate) use completion::CompletionVerb;
pub(crate) use files::{FilesVerb, SweepArgs};
pub(crate) use people::{PeopleVerb, SignOutArgs};
pub(crate) use recipients::{ListRecipientsArgs, RecipientsVerb};
pub(crate) use requests::RequestsArgs;
pub(crate) use schemas::SchemasCommand;
pub(crate) use search::SearchArgs;
pub(crate) use skills::{FlareSkills, SKILL};

pub(crate) use sharing::{
    ActivityArgs, GrantArgs, GrantsArgs, LoginArgs, LogoutArgs, RevokeArgs, ShareArgs, SharesArgs,
    ShowArgs,
};
pub(crate) use teams::{ListTeamsArgs, TeamsVerb};

use crate::built_in;
use crate::documents::{LOGIN, LOGOUT, METRICS, SERVE, SHOW};
use clap::{Args, Parser, Subcommand};
use crumbkit::commands::{COMMANDS_LIST, CommandsList};
use crumbkit::help::{Effects, Example, Help, Leaf};
use crumbkit::tool::{Exit, Failures};
use crumbkit::{NoInput, Tool, ViewFlags};
use crumbkit_usage::{
    SELF_FIGURES_LIST, SELF_RUNS_EXPORT, SELF_RUNS_LIST, SelfFigures, SelfRuns, SelfRunsExport,
    SelfUsage,
};
use std::path::PathBuf;

/// Share files with named people through a flare server, and run that
/// server behind a TLS proxy.
#[derive(Debug, Parser)]
#[command(name = "flare", version = built_in::VERSION.as_str())]
pub struct Cli {
    /// The command.
    #[command(subcommand)]
    pub(crate) command: Verb,
    /// The flags that choose how the result prints.
    #[command(flatten)]
    pub(crate) view: ViewFlags,
    /// The flag that tells flare that nobody can answer a question.
    #[command(flatten)]
    pub(crate) no_input: NoInput,
}

/// flare's commands.
#[derive(Debug, Subcommand)]
pub(crate) enum Verb {
    /// Serve the hosted site behind a TLS proxy until Ctrl-C or SIGTERM
    Serve(ServeArgs),
    /// Sign in to a flare server and keep its token in the Keychain
    Login(LoginArgs),
    /// Revoke and delete this computer's token
    Logout(LogoutArgs),
    /// Share a Markdown or HTML file
    ///
    /// Each image that the Markdown shows by a relative path, such as
    /// img/chart.png, is uploaded with the file: at most 10 images, each a
    /// PNG, JPEG, GIF or WebP file of at most 5 MiB, and at most 4 MiB with
    /// the file in all, or it fails with flare::images::body_too_large. The
    /// server removes each image's metadata, its GPS position included, and
    /// keeps its orientation and colour profile. An image file that does
    /// not exist fails with flare::images::missing, and one outside the
    /// Markdown file's folder fails with flare::images::outside_folder.
    Share(ShareArgs),
    /// Show one version of a share you can open, or its latest
    Show(ShowArgs),
    /// Grant a share to readers
    Grant(GrantArgs),
    /// End grants on a share
    Revoke(RevokeArgs),
    /// List grants
    Grants(GrantsArgs),
    /// List the requests for access to the flares you own
    ///
    /// A request lives 30 days. The list holds the 100 newest, and each
    /// request is followed by the flare grant command that answers it.
    Requests(RequestsArgs),
    /// Manage teams
    Teams {
        /// What to do with teams.
        #[command(subcommand)]
        command: TeamsVerb,
    },
    /// List or forget the people you shared with before
    Recipients {
        /// What to do with your past recipients.
        #[command(subcommand)]
        command: RecipientsVerb,
    },
    /// List your shares or those granted to you
    ///
    /// The server lists at most 500 shares in one answer. A list cut short
    /// names the next call with --cursor, which resumes the list after the
    /// last share printed, and --all follows the cursor until the list ends.
    Shares(SharesArgs),
    /// List responses and comments since a cursor
    Activity(ActivityArgs),
    /// List a flare's comments and replies
    Comments(CommentsArgs),
    /// Comment on a flare
    Comment(CommentArgs),
    /// Reply to a comment
    Reply(ReplyArgs),
    /// Edit a comment or reply you wrote
    CommentEdit(CommentEditArgs),
    /// Delete a comment or reply you wrote
    CommentDelete(CommentDeleteArgs),
    /// Search the shares you can open, newest first
    ///
    /// A search reads the shares you own and those granted to you directly
    /// or through a team. It searches the shares open to everyone signed
    /// in only with --everyone.
    ///
    /// A word or a "quoted phrase" matches inside a title, in any case.
    /// type:markdown or type:html filters by kind, and from:me, from: an
    /// address or from: a name this server knows filters by who shared it.
    /// A comma means any of, as in from:ana,me, a leading minus leaves a
    /// part out, and a space means every part must match. docs/search.md
    /// in the flare repository has more examples.
    Search(SearchArgs),
    /// Manage a hosted site's image files
    Files {
        /// What to do with the files.
        #[command(subcommand)]
        command: FilesVerb,
    },
    /// Sign one person out of a hosted site
    People {
        /// What to do with the person.
        #[command(subcommand)]
        command: PeopleVerb,
    },
    /// Count the metric lines in a flare server's log, by day
    ///
    /// The counts come from the metric lines that flare serve writes on
    /// standard error when its config sets log.metrics to true. Lines that
    /// are not metric lines are skipped and counted.
    Metrics(MetricsArgs),
    /// Print flare's shell completion script
    Completion {
        /// What to do with the completion script.
        #[command(subcommand)]
        command: CompletionVerb,
    },
    /// Explore flare's commands
    Commands {
        /// What to do with the commands.
        #[command(subcommand)]
        command: CommandsVerb,
    },
    /// Explore the JSON documents that flare prints
    Schemas {
        /// What to do with the documents.
        #[command(subcommand)]
        command: SchemasCommand,
    },
    /// Manage flare's agent skill
    Skills {
        /// What to do with the skill.
        #[command(subcommand)]
        command: FlareSkills,
    },
    /// Review flare's own use
    #[command(name = "self")]
    SelfCommand {
        /// What to review.
        #[command(subcommand)]
        command: SelfVerb,
    },
}

/// The commands for flare's own commands.
#[derive(Debug, Subcommand)]
pub(crate) enum CommandsVerb {
    /// List a branch of flare's commands with their arguments and examples
    List(CommandsList),
}

/// The commands that review flare itself.
#[derive(Debug, Subcommand)]
pub(crate) enum SelfVerb {
    /// Report the patterns in flare's usage log where callers waste effort
    Usage(SelfUsage),
    /// Work with the figures of each command in flare's usage log
    Figures {
        /// What to do with the figures.
        #[command(subcommand)]
        command: FiguresVerb,
    },
    /// Work with each run in flare's usage log
    Runs {
        /// What to do with the runs.
        #[command(subcommand)]
        command: RunsVerb,
    },
}

/// The commands for the figures in flare's usage log.
#[derive(Debug, Subcommand)]
pub(crate) enum FiguresVerb {
    /// List the figures of each command in flare's usage log
    List(SelfFigures),
}

/// The commands for the runs in flare's usage log.
#[derive(Debug, Subcommand)]
pub(crate) enum RunsVerb {
    /// List each run in flare's usage log, grouped by session
    List(SelfRuns),
    /// Print the records of flare's usage log after a run, oldest first
    Export(SelfRunsExport),
}

/// The arguments of `flare serve`.
#[derive(Debug, Args)]
pub(crate) struct ServeArgs {
    /// The config file, whose hosted section describes the site; without it, $XDG_CONFIG_HOME/flare/config.json or ~/.config/flare/config.json
    #[arg(long, value_name = "PATH")]
    pub(crate) config: Option<PathBuf>,
}

/// The arguments of `flare metrics`.
#[derive(Debug, Args)]
pub(crate) struct MetricsArgs {
    /// The log files to read, oldest first; without them, standard input
    #[arg(value_name = "FILE")]
    pub(crate) files: Vec<PathBuf>,
    /// How many day and metric counts to print, newest day first.
    #[command(flatten)]
    pub(crate) page: crumbkit::Page<10_000>,
}

/// Why flare's commands are verbs at the root.
const ROOT: &str = "each command names what a person does with the server flare shares through or the log a flare server writes";

/// flare's help and failures.
pub const TOOL: Tool = Tool::new()
    .help(
        Help::new()
            .root_verbs(
                &[
                    "serve", "login", "logout", "share", "show",
                    "grant", "revoke", "grants", "requests", "shares", "activity", "comments", "comment",
                    "reply", "comment-edit", "comment-delete", "search", "metrics",
                ],
                ROOT,
            )
            .leaves(&[
                Leaf::new(&["serve"])
                    // A serve run lasts until Ctrl-C or SIGTERM and needs the
                    // hosted site's stores and sign-in, so the example check,
                    // which stops a run after 10 seconds, cannot run it.
                    .examples(&[
                        Example::new(
                            &["--config", "/etc/flare/config.json"],
                            "Serve the hosted site that the config file describes",
                        ).needs(&["hosted"]),
                    ])
                    .effects(Effects::additive().open_world())
                    .document(SERVE),
    Leaf::new(&["login"])
        .examples(&[Example::new(
            &["https://flare.example.org"],
            "Sign in to a flare server in the browser and keep its token in the Keychain",
        ).needs(&["server", "browser"])])
        .effects(Effects::additive().open_world())
        .document(LOGIN),
    Leaf::new(&["logout"])
        .examples(&[Example::new(
            &[],
            "Revoke this computer's token and delete it from the Keychain",
        ).needs(&["server"])])
        .effects(Effects::destructive().open_world())
        .document(LOGOUT),
    sharing::SHARE_LEAF,
    Leaf::new(&["show"])
        .examples(&[
            Example::new(
                &["3f9c0a17e2b44d6f8a1c5b7e9d20f4a6"],
                "Show the latest version of a share",
            ).needs(&["server"]),
            Example::new(
                &["3f9c0a17e2b44d6f8a1c5b7e9d20f4a6", "--version", "1"],
                "Show the first version of a share",
            ).needs(&["server"]),
        ])
        .effects(Effects::read_only().open_world())
        .document(SHOW),
    sharing::GRANT_LEAF,
    sharing::REVOKE_LEAF,
    sharing::GRANTS_LEAF,
    requests::LEAF,
    teams::CREATE_LEAF,
    teams::ADD_LEAF,
    teams::REMOVE_LEAF,
    teams::LIST_LEAF,
    teams::SHOW_LEAF,
    teams::TRANSFER_LEAF,
    teams::DELETE_LEAF,
    recipients::LIST_LEAF,
    recipients::FORGET_LEAF,
    sharing::SHARES_LEAF,
    sharing::ACTIVITY_LEAF,
    comments::COMMENTS_LEAF,
    comments::COMMENT_LEAF,
    comments::REPLY_LEAF,
    comments::EDIT_LEAF,
    comments::DELETE_LEAF,
    search::LEAF,
    Leaf::new(&["metrics"])
        .examples(&[
            Example::new(&["flare.log"], "Count the metric lines in flare.log by day"),
            Example::new(
                &["flare.log.1", "flare.log", "--json"],
                "Count the metric lines of a rotated log and its newer file as JSON",
            ),
        ])
        .effects(Effects::read_only())
        .document(METRICS),
    files::SWEEP_LEAF,
    people::SIGN_OUT_LEAF,
                Leaf::new(&["commands", "list"])
                    .examples(&[
                        Example::new(&[], "List every command"),
                        Example::new(&["serve"], "List flare serve with its arguments"),
                    ])
                    .effects(Effects::read_only())
                    .document(COMMANDS_LIST),
                schemas::LIST_LEAF,
                schemas::SHOW_LEAF,
                completion::PRINT_LEAF,
                // The help of `self usage` names the log's file and the
                // variable that turns the log off. The reports of `self
                // usage`, `self figures list` and `self runs list` name the
                // first day of the 7, so their output changes each day and no
                // golden file can hold it.
                crumbkit_usage::self_usage_leaf!(&["self", "usage"], "flare", "FLARE_USAGE_LOG")
                    .examples(&[
                        Example::new(&[], "Report the findings of the last 7 days").needs(&["date"])
                    ]),
                Leaf::new(&["self", "figures", "list"])
                    .examples(&[Example::new(
                        &[],
                        "Print the figures of each command over the last 7 days",
                    )
                    .needs(&["date"])])
                    .effects(Effects::read_only())
                    .document(SELF_FIGURES_LIST),
                Leaf::new(&["self", "runs", "list"])
                    .examples(&[Example::new(
                        &[],
                        "Print each run of the last 7 days, grouped by session",
                    )
                    .needs(&["date"])])
                    .effects(Effects::read_only())
                    .document(SELF_RUNS_LIST),
                Leaf::new(&["self", "runs", "export"])
                    .examples(&[Example::new(
                        &["--json"],
                        "Print every line of the usage log as JSON",
                    )])
                    .effects(Effects::read_only())
                    .stream(SELF_RUNS_EXPORT),
                FlareSkills::install_leaf(&["skills", "install"]),
                FlareSkills::check_leaf(&["skills", "check"]),
                FlareSkills::print_leaf(&["skills", "print"]),
            ]),
    )
    .failures(
        Failures::new()
            .exits(&[
                Exit::new(130, "Ctrl-C stopped the server.").commands(&[&["serve"]]),
                Exit::new(2, "The search has an error, so it did not run.")
                    .commands(&[&["search"]])
                    .failures(&[crate::codes::search::SEARCH_INVALID]),
            ]),
    );
