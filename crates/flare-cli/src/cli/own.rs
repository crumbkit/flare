//! The commands that explore flare's own commands and review its usage.

use clap::Subcommand;
use crumbkit::commands::CommandsList;
use crumbkit_usage::{SelfFigures, SelfRuns, SelfRunsExport, SelfUsage};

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
