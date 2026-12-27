//! The arguments and help of `flare login`, `logout`, `share`, `show`,
//! `grant`, `revoke`, `grants`, `shares` and `activity`.

use super::values::typed;
use crate::built_in;
use crate::documents::{ACTIVITY, GRANT, GRANTS, REVOKE, SHARE, SHARES};
use clap::Args;
use crumbkit::help::{Effects, Example, Leaf};
use crumbkit::{DryRun, Page, Yes};
use flare_core::{CursorName, MAX_FLARES, MAX_GRANTS};
use std::num::NonZeroU32;
use std::path::PathBuf;

/// The arguments of `flare login`.
#[derive(Debug, Args)]
#[command(mut_args(|arg| built_in::login_arg(arg, built_in::BUILT_IN)))]
pub(crate) struct LoginArgs {
    /// The flare server, such as https://flare.example.org
    // A stock build requires it, and built_in.rs makes it optional in a
    // build with a default server.
    #[arg(value_name = "SERVER", required = true)]
    pub(crate) server: Option<String>,
    /// The token's label, 1 to 64 visible ASCII characters and spaces; without it, the label of this computer's earlier login to the server, else a new flare-cli-<hex>
    #[arg(long, value_name = "LABEL")]
    pub(crate) label: Option<String>,
}

/// The arguments of `flare logout`.
#[derive(Debug, Args)]
pub(crate) struct LogoutArgs {
    /// The confirmation that `--yes` gives without a question.
    #[command(flatten)]
    pub(crate) yes: Yes,
}

/// The arguments of `flare share`.
#[derive(Debug, Args)]
pub(crate) struct ShareArgs {
    /// The file: .md or .html
    #[arg(value_name = "FILE")]
    pub(crate) file: PathBuf,
    /// The title; without it, a Markdown file's first level-one heading, else the file name without its ending
    #[arg(long, value_name = "TITLE")]
    pub(crate) title: Option<String>,
    /// Readers, comma-separated: addresses, team:<name>, everyone
    #[arg(long, value_name = "WHO", value_delimiter = ',')]
    pub(crate) with: Vec<String>,
    /// The flares it responds to, whose owners become Readers; repeated or comma-separated
    #[arg(long, value_name = "ID", value_delimiter = ',')]
    pub(crate) re: Vec<String>,
    /// Publish the file as your share's next version
    ///
    /// It changes only the content; grants stay with flare grant.
    #[arg(long, value_name = "ID", conflicts_with_all = ["title", "with", "re"])]
    pub(crate) update: Option<String>,
    #[command(flatten)]
    pub(crate) dry_run: DryRun,
    /// With --dry-run, write the HTML here
    ///
    /// With --dry-run, --out replaces an existing file unless that file is the document being shared or one of its images.
    #[arg(long, value_name = "PATH", requires = "crumbkit_dry_run")]
    pub(crate) out: Option<PathBuf>,
}

/// The arguments of `flare show`.
#[derive(Debug, Args)]
pub(crate) struct ShowArgs {
    /// The share to show
    #[arg(value_name = "ID")]
    pub(crate) id: String,
    /// The version to show, a number from 1; without it, the latest
    #[arg(long, value_name = "N")]
    pub(crate) version: Option<NonZeroU32>,
}

/// The arguments of `flare grant`.
#[derive(Debug, Args)]
pub(crate) struct GrantArgs {
    /// The share to grant
    #[arg(value_name = "ID")]
    pub(crate) id: String,
    /// This flag names the people or groups who receive Reader access. You can repeat it or separate values with commas. Use an address, team:<name> with the name of a team you belong to, or everyone for the people that the server's sign-in rule allows. Only the share's owner can grant access to everyone.
    #[arg(long, value_name = "WHO", value_delimiter = ',')]
    pub(crate) with: Vec<String>,
    /// The flares the share responds to, repeated or separated by commas; only its owner may add them, and the flares' owners become Readers of it
    #[arg(long, value_name = "ID", value_delimiter = ',')]
    pub(crate) re: Vec<String>,
}

/// The arguments of `flare shares`.
#[derive(Debug, Args)]
pub(crate) struct SharesArgs {
    /// List the shares granted to you in place of your own
    #[arg(long)]
    pub(crate) with_me: bool,
    /// With --with-me, also list the shares open to everyone signed in
    #[arg(long, requires = "with_me")]
    pub(crate) everyone: bool,
    /// List the shares after this cursor, which an earlier flare shares printed
    #[arg(long, value_name = "CURSOR")]
    pub(crate) cursor: Option<String>,
    /// How many shares to list; --all follows the cursor to the end.
    #[command(flatten)]
    pub(crate) page: Page<50, 500>,
}

/// The arguments of `flare activity`.
#[derive(Debug, Args)]
pub(crate) struct ActivityArgs {
    /// The flares whose responses and comments to list, at most 16
    #[arg(value_name = "FLARE", required = true, num_args = 1..=MAX_FLARES)]
    pub(crate) flares: Vec<String>,
    /// List only activity after this cursor, which an earlier call printed
    #[arg(long, value_name = "CURSOR")]
    pub(crate) since: Option<String>,
    /// Continue from the cursor saved as NAME, the larger of this computer's and the server's, and save where this call ends
    #[arg(long, value_name = "NAME", value_parser = typed::<CursorName>)]
    pub(crate) since_last: Option<CursorName>,
    /// How many items to list; --all follows the cursor to the newest.
    #[command(flatten)]
    pub(crate) page: Page<50, 100>,
}

/// The arguments of `flare revoke`.
#[derive(Debug, Args)]
pub(crate) struct RevokeArgs {
    /// The share whose grants end
    #[arg(value_name = "ID")]
    pub(crate) id: String,
    /// This flag names the people or groups whose grants end. You can repeat it or separate values with commas. Use an address, team:<name> with a team's name, or everyone. Only the share's owner can end an everyone grant.
    #[arg(long, value_name = "WHO", value_delimiter = ',', required = true)]
    pub(crate) with: Vec<String>,
    /// The confirmation that `--yes` gives without a question.
    #[command(flatten)]
    pub(crate) yes: Yes,
}

/// The arguments of `flare grants`.
#[derive(Debug, Args)]
pub(crate) struct GrantsArgs {
    /// The share whose grants to list; you must own it or hold Admin on it
    #[arg(value_name = "ID")]
    pub(crate) id: String,
    /// How many grants to print; a share holds at most the server's limit.
    #[command(flatten)]
    pub(crate) page: Page<MAX_GRANTS, MAX_GRANTS>,
}

/// The help of `flare share`.
pub(super) const SHARE_LEAF: Leaf = Leaf::new(&["share"])
        .examples(&[
            Example::new(
                &["review.md", "--with", "ana@example.org,jo@example.org"],
                "Share review.md with two people",
            ).needs(&["server"]),
            Example::new(
                &["answer.md", "--re", "3f9c0a17e2b44d6f8a1c5b7e9d20f4a6"],
                "Share answer.md as a response to a flare",
            ).needs(&["server"]),
            Example::new(
                &["review.md", "--update", "3f9c0a17e2b44d6f8a1c5b7e9d20f4a6"],
                "Publish review.md as the next version of a share you own",
            ).needs(&["server"]),
            Example::new(
                &["review.md", "--dry-run", "--out", "review.html"],
                "Check review.md as the server would and write its HTML to review.html, sharing nothing",
            ),
        ])
        .effects(Effects::additive().open_world())
        .document(SHARE);

/// The help of `flare grant`.
pub(super) const GRANT_LEAF: Leaf = Leaf::new(&["grant"])
    .examples(&[
        Example::new(
            &[
                "3f9c0a17e2b44d6f8a1c5b7e9d20f4a6",
                "--with",
                "mei@example.org",
            ],
            "Grant a share to one more person",
        )
        .needs(&["server"]),
        Example::new(
            &["3f9c0a17e2b44d6f8a1c5b7e9d20f4a6", "--with", "team:design"],
            "Grant a share to the members of a team you belong to",
        )
        .needs(&["server"]),
        Example::new(
            &["3f9c0a17e2b44d6f8a1c5b7e9d20f4a6", "--with", "everyone"],
            "Open a share you own to everyone signed in",
        )
        .needs(&["server"]),
    ])
    .effects(Effects::additive().open_world())
    .document(GRANT);

/// The help of `flare revoke`.
pub(super) const REVOKE_LEAF: Leaf = Leaf::new(&["revoke"])
    .examples(&[
        Example::new(
            &[
                "3f9c0a17e2b44d6f8a1c5b7e9d20f4a6",
                "--with",
                "mei@example.org",
                "--yes",
            ],
            "End one person's grant on a share",
        )
        .needs(&["server"]),
        Example::new(
            &[
                "3f9c0a17e2b44d6f8a1c5b7e9d20f4a6",
                "--with",
                "everyone",
                "--yes",
            ],
            "Close a share you own to everyone signed in",
        )
        .needs(&["server"]),
    ])
    .effects(Effects::destructive().open_world())
    .document(REVOKE);

/// The help of `flare grants`.
pub(super) const GRANTS_LEAF: Leaf = Leaf::new(&["grants"])
    .examples(&[Example::new(
        &["3f9c0a17e2b44d6f8a1c5b7e9d20f4a6"],
        "List the people, teams and everyone grants of a share",
    )
    .needs(&["server"])])
    .effects(Effects::read_only().open_world())
    .document(GRANTS);

/// The help leaf of `flare shares`.
pub(super) const SHARES_LEAF: Leaf = Leaf::new(&["shares"])
    .examples(&[
        Example::new(&[], "List your shares, newest first").needs(&["server"]),
        Example::new(
            &["--with-me", "--limit", "20"],
            "List the 20 newest shares granted to you",
        )
        .needs(&["server"]),
        Example::new(
            &[
                "--with-me",
                "--cursor",
                "fs1.AQAAAABpJIEAqqqqqqqqqqqqqqqqqqqqqg",
            ],
            "List the shares granted to you after the cursor an earlier call printed",
        )
        .needs(&["server"]),
    ])
    .effects(Effects::read_only().open_world())
    .document(SHARES);

/// The help leaf of `flare activity`.
pub(super) const ACTIVITY_LEAF: Leaf = Leaf::new(&["activity"])
    .examples(&[
        Example::new(
            &["3f9c0a17e2b44d6f8a1c5b7e9d20f4a6"],
            "List the responses to a flare, oldest first",
        ).needs(&["server"]),
        Example::new(
            &["3f9c0a17e2b44d6f8a1c5b7e9d20f4a6", "--since", "fc1.AAAAAAAAAC8"],
            "List the activity after the cursor an earlier call printed",
        ).needs(&["server"]),
        Example::new(
            &["3f9c0a17e2b44d6f8a1c5b7e9d20f4a6", "--since-last", "inbox"],
            "List what is new since the last call that used the name inbox, then save where this one ends",
        ).needs(&["server"]),
    ])
    .effects(Effects::additive().all_or_none().open_world())
    .document(ACTIVITY);
