//! The `flare` command: share files through a flare server's share API, and
//! serve that server behind a TLS proxy.
//!
//! The library holds the whole command, so its tests can pass the parser
//! and the tool record to crumbkit-test. The binary calls [`run`].
//!
//! The command is thin. [`run`] parses with crumbkit, reads the environment
//! once into a snapshot, and each command builds the stores and the
//! authenticator it needs and calls flare-server. `login`, `logout`, `share`, `show`, `grant`,
//! `shares`, `activity`, `comments`, `comment`, `reply`, `comment-edit`,
//! `comment-delete`, `search`, `teams` and `recipients` call a flare server's share API with the token that
//! `login` keeps in the Keychain; `share --dry-run` calls no server.
//! `metrics` totals the metric lines of a server's log. `files sweep`
//! deletes the image files that no version lists from a hosted site's
//! bucket. `people sign-out` ends one person's sessions and tokens on a
//! hosted site. `serve` is the only long-running command; the
//! others run to their end on a runtime of their own.
#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "BASE-5: test code"))]

mod activity;
mod bounded;
mod built_in;
mod cli;
mod client;
pub mod codes;
mod comments;
mod config;
mod cursors;
mod documents;
mod env;
mod files;
mod keychain;
mod log;
mod login;
mod metrics;
mod nonce;
mod opener;
mod origin;
mod people;
mod recipients;
mod requests;
mod search;
mod serve;
mod sharing;
mod state_home;
mod teams;
mod token_command;

pub use cli::{Cli, TOOL};
pub use codes::CODES;

use clap::CommandFactory as _;
use cli::{
    CommandsVerb, CommentEditArgs, CompletionVerb, FiguresVerb, FilesVerb, PeopleVerb,
    RecipientsVerb, RunsVerb, SKILL, SchemasCommand, SelfVerb, TeamsVerb, Verb,
};
use codes::Failed;
use env::Snapshot;
use std::process::ExitCode;

/// The exit code after Ctrl-C (CLI-8).
const INTERRUPTED: u8 = 130;

/// Answers a shell's completion request, which the script that `flare
/// completion print` prints sends at each Tab press, and returns its exit
/// code, or `None` for an ordinary run. The binary calls it before anything
/// else, so a completion request writes no usage log line.
#[must_use]
pub fn complete() -> Option<ExitCode> {
    crumbkit::complete(Cli::command)
}

/// Parses the command line, runs the command and returns the exit code.
/// `interrupted` marks the usage log's line as a run that Ctrl-C ended.
pub fn run(interrupted: impl Fn()) -> ExitCode {
    let (cli, mut run) = match crumbkit::parse::<Cli>(&TOOL) {
        Ok(parsed) => parsed,
        Err(stop) => return stop.exit_code(),
    };
    let env = Snapshot::capture();
    // Every command but `flare serve`, which takes its own signals, stops
    // the children it started when a signal ends it. When the forwarder
    // cannot start, the command runs without it.
    if !matches!(cli.command, Verb::Serve(_)) {
        let _ = crumbkit_process::forward::install();
    }
    match cli.command {
        Verb::Serve(args) => match block_on(true, serve::run(&args, &env)) {
            Ok((served, serve::Stop::Interrupted)) => {
                interrupted();
                let _ = crumbkit::finish(run, documents::SERVE, Ok::<_, Failed>(served));
                ExitCode::from(INTERRUPTED)
            }
            result => crumbkit::finish(run, documents::SERVE, result.map(|(served, _)| served)),
        },
        Verb::Login(args) => {
            let result = block_on(false, login::login(&args, &env)).map(login::reported);
            crumbkit::finish(run, documents::LOGIN, result)
        }
        Verb::Logout(args) => {
            let question = "Revoke this computer's flare token and delete it from the Keychain?";
            if let Err(refused) = run.confirm(args.yes, question) {
                return crumbkit::finish(run, documents::LOGOUT, Err(refused));
            }
            let result = block_on(false, login::logout(&env));
            crumbkit::finish(run, documents::LOGOUT, result)
        }
        Verb::Share(args) => {
            let dry_run = run.is_dry_run();
            let result = block_on(false, sharing::share(&args, dry_run, &env));
            // clap takes --out only with --dry-run, so a run that succeeds
            // with it wrote a file.
            if args.out.is_some() && result.is_ok() {
                return sharing::finish_written(run, result);
            }
            crumbkit::finish(run, documents::SHARE, result)
        }
        Verb::Show(args) => {
            let result = block_on(false, sharing::show(&args, &env));
            crumbkit::finish(run, documents::SHOW, result)
        }
        Verb::Grant(args) => {
            let result = block_on(false, sharing::grant(&args, &env));
            crumbkit::finish(run, documents::GRANT, result)
        }
        Verb::Revoke(args) => {
            let question = format!("End these grants on the share {}?", args.id);
            if let Err(refused) = run.confirm(args.yes, &question) {
                return crumbkit::finish(run, documents::REVOKE, Err(refused));
            }
            let result = block_on(false, sharing::revoke(&args, &env));
            crumbkit::finish(run, documents::REVOKE, result)
        }
        Verb::Grants(args) => {
            let result = block_on(false, sharing::grants(&args, &env));
            crumbkit::finish(run, documents::GRANTS, result)
        }
        Verb::Requests(args) => {
            let result = block_on(false, requests::requests(&args, &env));
            crumbkit::finish(run, requests::REQUESTS, result)
        }
        Verb::Teams { command } => run_teams(run, command, &env),
        Verb::Recipients { command } => run_recipients(run, command, &env),
        Verb::Shares(args) => {
            let result = block_on(false, sharing::shares(&args, &env));
            crumbkit::finish(run, documents::SHARES, result)
        }
        Verb::Activity(args) => {
            let result = block_on(false, activity::activity(&args, &env));
            crumbkit::finish(run, documents::ACTIVITY, result)
        }
        Verb::Comments(args) => {
            let result = block_on(false, comments::comments(&args, &env));
            crumbkit::finish(run, documents::COMMENTS, result)
        }
        Verb::Comment(args) => {
            let result = block_on(false, comments::comment(&args, &env));
            crumbkit::finish(run, documents::COMMENT, result)
        }
        Verb::Reply(args) => {
            let result = block_on(false, comments::reply(&args, &env));
            crumbkit::finish(run, documents::REPLY, result)
        }
        Verb::CommentEdit(args) => run_comment_edit(run, &args, &env),
        Verb::CommentDelete(args) => {
            let question = "Delete this comment? Its text is erased and cannot be restored.";
            if let Err(refused) = run.confirm(args.yes, question) {
                return crumbkit::finish(run, documents::COMMENT_DELETE, Err(refused));
            }
            let result = block_on(false, comments::delete(&args, &env));
            crumbkit::finish(run, documents::COMMENT_DELETE, result)
        }
        Verb::Files {
            command: FilesVerb::Sweep(args),
        } => {
            let question = "Delete the image files in the bucket that no version lists?";
            if let Err(refused) = run.confirm(args.yes, question) {
                return crumbkit::finish(run, files::FILES_SWEEP, Err(refused));
            }
            let result = block_on(false, files::sweep(&args, &env));
            crumbkit::finish(run, files::FILES_SWEEP, result)
        }
        Verb::People {
            command: PeopleVerb::SignOut(args),
        } => {
            // The person and the site are read first, so that the question
            // can name them and a person of the wrong kind is refused before
            // anything is asked.
            let target = match people::target(&args, &env) {
                Ok(target) => target,
                Err(failed) => return crumbkit::finish(run, people::PEOPLE_SIGN_OUT, Err(failed)),
            };
            if let Err(refused) = run.confirm(args.yes, &target.question()) {
                return crumbkit::finish(run, people::PEOPLE_SIGN_OUT, Err(refused));
            }
            let result = block_on(false, people::sign_out(target));
            crumbkit::finish(run, people::PEOPLE_SIGN_OUT, result)
        }
        Verb::Search(args) => {
            let result = block_on(false, search::search(&args, &env));
            crumbkit::finish(run, search::SEARCH, result)
        }
        Verb::Metrics(args) => {
            let result = metrics::run(&args);
            crumbkit::finish(run, documents::METRICS, result)
        }
        Verb::Completion {
            command: CompletionVerb::Print(args),
        } => {
            let result = crumbkit::completion::print(Cli::command, &args);
            crumbkit::finish(run, crumbkit::completion::COMPLETION_PRINT, result)
        }
        Verb::Commands {
            command: CommandsVerb::List(args),
        } => {
            let result = crumbkit::commands::list(&mut run, &TOOL, &args);
            crumbkit::finish(run, crumbkit::commands::COMMANDS_LIST, result)
        }
        Verb::Schemas {
            command: SchemasCommand::List(args),
        } => {
            let result = crumbkit::schemas::list(&mut run, &TOOL, &args);
            crumbkit::finish(run, crumbkit::schemas::SCHEMAS_LIST, result)
        }
        Verb::Schemas {
            command: SchemasCommand::Show(args),
        } => {
            let result = crumbkit::schemas::show(&mut run, &TOOL, &args);
            crumbkit::finish(run, crumbkit::schemas::SCHEMAS_SHOW, result)
        }
        Verb::SelfCommand { command } => self_command(run, command),
        Verb::Skills { command } => crumbkit_skills::run(run, &[SKILL], command),
    }
}

/// Runs one of flare's `self` commands, which read flare's usage log
/// through crumbkit-usage, and returns the process's exit code.
fn self_command(mut run: crumbkit::Run, command: SelfVerb) -> ExitCode {
    match command {
        SelfVerb::Usage(args) => {
            let result = Ok::<_, crumbkit::Error>(crumbkit_usage::findings(&mut run, &TOOL, &args));
            crumbkit::finish(run, crumbkit_usage::SELF_USAGE, result)
        }
        SelfVerb::Figures {
            command: FiguresVerb::List(args),
        } => {
            let result = Ok::<_, crumbkit::Error>(crumbkit_usage::figures(&mut run, &TOOL, &args));
            crumbkit::finish(run, crumbkit_usage::SELF_FIGURES_LIST, result)
        }
        SelfVerb::Runs {
            command: RunsVerb::List(args),
        } => {
            let result = Ok::<_, crumbkit::Error>(crumbkit_usage::runs(&mut run, &TOOL, &args));
            crumbkit::finish(run, crumbkit_usage::SELF_RUNS_LIST, result)
        }
        SelfVerb::Runs {
            command: RunsVerb::Export(args),
        } => crumbkit_usage::export(run, &args),
    }
}

/// Runs `flare comment-edit` once the person has confirmed, because flare
/// keeps no earlier text of a comment.
fn run_comment_edit(mut run: crumbkit::Run, args: &CommentEditArgs, env: &Snapshot) -> ExitCode {
    let question =
        "Replace this comment's text? Its earlier text is not kept and cannot be restored.";
    if let Err(refused) = run.confirm(args.yes, question) {
        return crumbkit::finish(run, documents::COMMENT_EDIT, Err(refused));
    }
    let result = block_on(false, comments::edit(args, env));
    crumbkit::finish(run, documents::COMMENT_EDIT, result)
}

/// Runs one `flare recipients` command.
fn run_recipients(mut run: crumbkit::Run, command: RecipientsVerb, env: &Snapshot) -> ExitCode {
    use documents::recipients::{RECIPIENTS_FORGET, RECIPIENTS_LIST};
    match command {
        RecipientsVerb::List(args) => {
            let result = block_on(false, recipients::list(&args, env));
            crumbkit::finish(run, RECIPIENTS_LIST, result)
        }
        RecipientsVerb::Forget(args) => {
            let question = format!(
                "Forget {}? The sharing dialog stops suggesting them, and their grants stay.",
                args.person
            );
            if let Err(refused) = run.confirm(args.yes, &question) {
                return crumbkit::finish(run, RECIPIENTS_FORGET, Err(refused));
            }
            let result = block_on(false, recipients::forget(&args.person, env));
            crumbkit::finish(run, RECIPIENTS_FORGET, result)
        }
    }
}

/// Runs one `flare teams` command.
fn run_teams(mut run: crumbkit::Run, command: TeamsVerb, env: &Snapshot) -> ExitCode {
    use documents::teams::{
        TEAMS_ADD, TEAMS_CREATE, TEAMS_DELETE, TEAMS_LIST, TEAMS_REMOVE, TEAMS_SHOW, TEAMS_TRANSFER,
    };
    match command {
        TeamsVerb::Create(args) => {
            let result = block_on(false, teams::create(&args.name, env));
            crumbkit::finish(run, TEAMS_CREATE, result)
        }
        TeamsVerb::Add(args) => {
            let result = block_on(false, teams::members(&args.name, &args.with, true, env));
            crumbkit::finish(run, TEAMS_ADD, result)
        }
        TeamsVerb::Remove(args) => {
            let question = format!("Remove these people from the team {}?", args.members.name);
            if let Err(refused) = run.confirm(args.yes, &question) {
                return crumbkit::finish(run, TEAMS_REMOVE, Err(refused));
            }
            let members = &args.members;
            let result = block_on(
                false,
                teams::members(&members.name, &members.with, false, env),
            );
            crumbkit::finish(run, TEAMS_REMOVE, result)
        }
        TeamsVerb::List(args) => {
            let result = block_on(false, teams::list(&args, env));
            crumbkit::finish(run, TEAMS_LIST, result)
        }
        TeamsVerb::Show(args) => {
            let result = block_on(false, teams::show(&args.names, env));
            crumbkit::finish(run, TEAMS_SHOW, result)
        }
        TeamsVerb::Transfer(args) => {
            let question = format!(
                "Hand the team {} to {}? They become its owner, and you can no longer manage it.",
                args.name, args.to
            );
            if let Err(refused) = run.confirm(args.yes, &question) {
                return crumbkit::finish(run, TEAMS_TRANSFER, Err(refused));
            }
            let result = block_on(false, teams::transfer(&args.name, &args.to, env));
            crumbkit::finish(run, TEAMS_TRANSFER, result)
        }
        TeamsVerb::Delete(args) => {
            let question = format!(
                "Delete the team {}? Its grant is removed from every flare, its members lose that access, and its name becomes free.",
                args.name
            );
            if let Err(refused) = run.confirm(args.yes, &question) {
                return crumbkit::finish(run, TEAMS_DELETE, Err(refused));
            }
            let result = block_on(false, teams::delete(&args.name, env));
            crumbkit::finish(run, TEAMS_DELETE, result)
        }
    }
}

/// Runs `future` to its end on a new runtime: one with a thread per core
/// for `serve`, and one on this thread for the other commands.
fn block_on<T>(serve: bool, future: impl Future<Output = Result<T, Failed>>) -> Result<T, Failed> {
    let mut builder = if serve {
        tokio::runtime::Builder::new_multi_thread()
    } else {
        tokio::runtime::Builder::new_current_thread()
    };
    match builder.enable_all().build() {
        Ok(runtime) => runtime.block_on(future),
        Err(error) => Err(Failed::System {
            problem: format!("the async runtime could not start: {error}"),
        }),
    }
}
