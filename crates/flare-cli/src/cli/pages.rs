//! The arguments of `flare publish` and `flare bind`, which write a board's
//! pages and bindings.

use super::BoardArgs;
use clap::Args;
use crumbkit::DryRun;
use std::path::PathBuf;

/// The arguments of `flare publish`.
#[derive(Debug, Args)]
pub(crate) struct PublishArgs {
    /// The page's file: .html for HTML, .md for Markdown
    #[arg(value_name = "FILE")]
    pub(crate) file: PathBuf,
    /// The page's name, one segment of lowercase letters, digits and dashes
    #[arg(long, value_name = "NAME")]
    pub(crate) name: String,
    /// A JSON file that lists the page's slots
    #[arg(long, value_name = "FILE")]
    pub(crate) slots: Option<PathBuf>,
    /// Where the board is and the program that reads it.
    #[command(flatten)]
    pub(crate) board: BoardArgs,
    /// Check the page and print what would be published, and publish nothing.
    #[command(flatten)]
    pub(crate) dry_run: DryRun,
}

/// The arguments of `flare bind`.
#[derive(Debug, Args)]
pub(crate) struct BindArgs {
    /// The page the binding fills
    #[arg(value_name = "PAGE")]
    pub(crate) page: String,
    /// The binding's name, one segment of lowercase letters, digits and dashes
    #[arg(long, value_name = "NAME")]
    pub(crate) name: String,
    /// Each slot and the record that fills it, as SLOT=PATH, separated by spaces
    #[arg(value_name = "SLOT=PATH", required = true, num_args = 1..)]
    pub(crate) fills: Vec<String>,
    /// Where the board is and the program that reads it.
    #[command(flatten)]
    pub(crate) board: BoardArgs,
    /// Check the fills and print what would be saved, and save nothing.
    #[command(flatten)]
    pub(crate) dry_run: DryRun,
}
