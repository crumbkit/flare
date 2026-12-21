//! The arguments and help of `flare recipients`.

use crate::documents::recipients::{RECIPIENTS_FORGET, RECIPIENTS_LIST};
use clap::{Args, Subcommand};
use crumbkit::help::{Effects, Example, Leaf};
use crumbkit::{Page, Yes};

/// The commands of `flare recipients`.
#[derive(Debug, Subcommand)]
pub(crate) enum RecipientsVerb {
    /// List the people you shared with before, which the sharing dialog suggests
    ///
    /// The server keeps the 200 people you shared with most recently and
    /// lists at most 20, most recently shared first. The server does not say
    /// whether it keeps more than it lists. When it returns 20 people, the
    /// command cannot know whether there are more, so it leaves out the
    /// total and marks the list as truncated.
    List(ListRecipientsArgs),
    /// Forget one person, so the sharing dialog stops suggesting them; their grants stay
    Forget(ForgetRecipientArgs),
}

/// The arguments of `flare recipients list`.
#[derive(Debug, Args)]
pub(crate) struct ListRecipientsArgs {
    /// Only the people whose identifier contains this text, at most 254 bytes
    #[arg(long, value_name = "TEXT")]
    pub(crate) like: Option<String>,
    /// How many people to list; the server answers at most 20.
    #[command(flatten)]
    pub(crate) page: Page<20, 20>,
}

/// The arguments of `flare recipients forget`.
#[derive(Debug, Args)]
pub(crate) struct ForgetRecipientArgs {
    /// The person: an email address or a username, as the server names people
    #[arg(value_name = "PERSON")]
    pub(crate) person: String,
    /// The confirmation that `--yes` gives without a question.
    #[command(flatten)]
    pub(crate) yes: Yes,
}

/// The help of `flare recipients list`.
pub(super) const LIST_LEAF: Leaf = Leaf::new(&["recipients", "list"])
    .examples(&[
        Example::new(&[], "List the people you shared with before").needs(&["server"]),
        Example::new(
            &["--like", "example.org"],
            "List the people at example.org you shared with before",
        )
        .needs(&["server"]),
    ])
    .effects(Effects::read_only().open_world())
    .document(RECIPIENTS_LIST);

/// The help of `flare recipients forget`.
pub(super) const FORGET_LEAF: Leaf = Leaf::new(&["recipients", "forget"])
    .examples(&[Example::new(
        &["mei@example.org", "--yes"],
        "Stop suggesting mei@example.org in the sharing dialog",
    )
    .needs(&["server"])])
    .effects(Effects::destructive().idempotent().open_world())
    .document(RECIPIENTS_FORGET);
