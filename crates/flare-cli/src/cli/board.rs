//! The grammar of the commands that serve and change a board: `flare
//! serve`, `open`, `publish` and `bind`.

use clap::Args;
use crumbkit::DryRun;
use std::path::PathBuf;

/// Where the board is, and the program that reads it.
#[derive(Debug, Args)]
pub(crate) struct BoardArgs {
    /// The board's directory; without it, the nearest directory at or above the current one that holds .board/board.json
    #[arg(long, value_name = "DIR")]
    pub(crate) board: Option<PathBuf>,
    /// The board program; without it, FLARE_BOARD, then the first board on PATH
    #[arg(long, value_name = "PATH")]
    pub(crate) board_program: Option<PathBuf>,
}

/// The arguments of `flare serve`.
#[derive(Debug, Args)]
pub(crate) struct ServeArgs {
    /// Where the board is and the program that reads it.
    #[command(flatten)]
    pub(crate) board: BoardArgs,
    /// The launch host's port on 127.0.0.1; 0 picks a free port. A hosted server listens on hosted.listen instead
    #[arg(long, value_name = "N", default_value_t = 0)]
    pub(crate) port: u16,
    /// The config file, whose hosted section serves the share API behind a TLS proxy; without it, $XDG_CONFIG_HOME/flare/config.json or ~/.config/flare/config.json
    #[arg(long, value_name = "PATH")]
    pub(crate) config: Option<PathBuf>,
    /// Stop after this long without a request, such as 30m or 8h. A hosted server never stops by itself
    #[arg(long, value_name = "DURATION", default_value = "8h", value_parser = crate::duration::parse)]
    pub(crate) idle_exit: std::time::Duration,
}

/// The arguments of `flare open`.
#[derive(Debug, Args)]
pub(crate) struct OpenArgs {
    /// The page or binding to open; without it, the index
    #[arg(value_name = "NAME")]
    pub(crate) name: Option<String>,
    /// The board's directory; without it, the nearest directory at or above the current one that holds .board/board.json
    #[arg(long, value_name = "DIR")]
    pub(crate) board: Option<PathBuf>,
}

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
