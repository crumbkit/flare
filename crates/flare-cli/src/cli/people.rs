//! The arguments and help of `flare people`.

use crate::people::PEOPLE_SIGN_OUT;
use clap::{Args, Subcommand};
use crumbkit::Yes;
use crumbkit::help::{Effects, Example, Leaf};
use std::path::PathBuf;

/// The commands of `flare people`.
#[derive(Debug, Subcommand)]
pub(crate) enum PeopleVerb {
    /// End every session and revoke every token of one person on the hosted site
    ///
    /// The person's next page asks them to sign in, and their next flare
    /// command fails with flare::tokens::sign_in_needed. The command ends
    /// the person's sessions, waits 61 seconds, ends any session they
    /// opened meanwhile, deletes their login codes and revokes their
    /// tokens. A session it has ended issues no login code, and a code it
    /// has deleted buys no token. A person whose account the site's admit
    /// rule still admits can sign in again, so suspend or remove the
    /// account first; the command warns when it finds a session after the
    /// wait. It acts on the table that --config names, and a second run
    /// finishes the work of one that stopped.
    SignOut(SignOutArgs),
}

/// The arguments of `flare people sign-out`.
#[derive(Debug, Args)]
pub(crate) struct SignOutArgs {
    /// The person: an address, or a username on a site under hosted.identity's username_claim
    #[arg(value_name = "PERSON")]
    pub(crate) person: String,
    /// The config file whose hosted.stores names the table; without it, $XDG_CONFIG_HOME/flare/config.json or ~/.config/flare/config.json
    #[arg(long, value_name = "PATH")]
    pub(crate) config: Option<PathBuf>,
    /// The confirmation that `--yes` gives without a question.
    #[command(flatten)]
    pub(crate) yes: Yes,
}

/// The help of `flare people sign-out`.
pub(super) const SIGN_OUT_LEAF: Leaf = Leaf::new(&["people", "sign-out"])
    .examples(&[Example::new(
        &["ana@content.example", "--config", "/etc/flare/config.json", "--yes"],
        "End every session and revoke every token of ana@content.example on the site that /etc/flare/config.json describes",
    )
    .needs(&["stores"])])
    .effects(Effects::destructive().idempotent().open_world())
    .document(PEOPLE_SIGN_OUT);
