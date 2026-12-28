//! The arguments and help of `flare delete`.

use crate::delete::SHARE_DELETE;
use clap::Args;
use crumbkit::Yes;
use crumbkit::help::{Effects, Example, Leaf};
use std::path::PathBuf;

/// The arguments of `flare delete`.
#[derive(Debug, Args)]
pub(crate) struct DeleteArgs {
    /// The share's id
    #[arg(value_name = "SHARE")]
    pub(crate) id: String,
    /// Delete on the stores that this config file's hosted.stores names, as the site's operator, for a share of any owner
    #[arg(long, value_name = "PATH")]
    pub(crate) config: Option<PathBuf>,
    /// The confirmation that `--yes` gives without a question.
    #[command(flatten)]
    pub(crate) yes: Yes,
}

/// The help of `flare delete`.
pub(super) const LEAF: Leaf = Leaf::new(&["delete"])
    .examples(&[
        Example::new(
            &["3f9c0a17e2b44d6f8a1c5b7e9d20f4a6"],
            "Delete a share you own, after a question",
        )
        .needs(&["server"]),
        Example::new(
            &[
                "3f9c0a17e2b44d6f8a1c5b7e9d20f4a6",
                "--config",
                "/etc/flare/config.json",
                "--yes",
            ],
            "Delete any owner's share on the stores that /etc/flare/config.json names, without a question",
        )
        .needs(&["stores"]),
    ])
    .effects(Effects::destructive().idempotent().open_world())
    .document(SHARE_DELETE);
