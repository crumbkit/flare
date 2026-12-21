//! The grammar and help of `flare requests`.

use crate::requests::REQUESTS;
use clap::Args;
use crumbkit::help::{Effects, Example, Leaf};

/// The arguments of `flare requests`, which takes none.
#[derive(Debug, Args)]
pub(crate) struct RequestsArgs {}

/// The help of `flare requests`.
pub(super) const LEAF: Leaf = Leaf::new(&["requests"])
    .examples(&[Example::new(
        &[],
        "List who asked for access to your flares, with the command that grants each",
    )
    .needs(&["server"])])
    .effects(Effects::read_only().open_world())
    .document(REQUESTS);
