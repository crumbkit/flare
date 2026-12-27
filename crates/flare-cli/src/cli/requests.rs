//! The grammar and help of `flare requests`.

use crate::requests::REQUESTS;
use clap::Args;
use crumbkit::Page;
use crumbkit::help::{Effects, Example, Leaf};
use flare_core::MAX_LISTED_REQUESTS;

/// The arguments of `flare requests`.
#[derive(Debug, Args)]
pub(crate) struct RequestsArgs {
    /// How many requests to print; the server lists at most its limit.
    #[command(flatten)]
    pub(crate) page: Page<MAX_LISTED_REQUESTS, MAX_LISTED_REQUESTS>,
}

/// The help of `flare requests`.
pub(super) const LEAF: Leaf = Leaf::new(&["requests"])
    .examples(&[Example::new(
        &[],
        "List who asked for access to your flares, with the command that grants each",
    )
    .needs(&["server"])])
    .effects(Effects::read_only().open_world())
    .document(REQUESTS);
