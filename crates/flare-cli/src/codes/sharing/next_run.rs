//! What a missing, unreadable or failed answer means for running a sharing
//! command again, and the recoveries that follow from it.

use super::SharingFailed;
use crate::codes::Failed;
use crumbkit::{Call, Recovery, Then};
use flare_contract::ApiCode;

/// What a missing or unreadable answer means for running the command again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NextRun {
    /// The request did nothing on the server: the server refused it, or
    /// flare could not connect and sent nothing. The next run starts clean.
    Clean,
    /// The server may have done what the request asked: it answered with a
    /// success status or a 5xx that flare cannot read, or it did not answer
    /// after the request was sent. A command whose next run ends in the same
    /// state, such as a read or `flare grant`, keeps this, and a command
    /// that writes a share or a version turns it into
    /// [`NextRun::CheckShares`] with `Failed::after_a_write`, and a
    /// comment or a reply sent with a key flare drew turns it into
    /// [`NextRun::Repeat`] with `Failed::after_a_keyed_write`.
    MaybeDone,
    /// The server may have made the share or the version, and the share API
    /// takes no idempotency key, so a second run could make a second one.
    CheckShares,
    /// The server may have made the comment or the reply, and this call,
    /// the same command with the key the failed run sent, gets the first
    /// one back in place of making a second.
    Repeat(Box<Call>),
}

/// The recovery after a write that may have happened: check `flare
/// shares`, and run the command again only when it lists no such share.
/// crumbkit prints the repair, then ", then run the same command again",
/// which ends the sentence that the repair starts.
pub(super) fn check_shares() -> Recovery {
    Recovery::after(
        "check whether flare shares lists the share or the version this command meant to make; if it does, nothing more is needed; if it does not",
        Then::Retry,
    )
}

/// The recovery of [`SharingFailed::BadAnswer`]: check the server and run
/// the command again, or, after a write that may have happened, check
/// `flare shares` first.
pub(super) fn bad_answer(next: &NextRun) -> Recovery {
    match next {
        NextRun::Clean | NextRun::MaybeDone => Recovery::after(
            "check that the server runs flare with the share API",
            Then::Retry,
        ),
        NextRun::CheckShares => check_shares(),
        NextRun::Repeat(call) => Recovery::Run(Call::clone(call)),
    }
}

/// Whether `code`, as the answer to a write, leaves open whether the write
/// happened: `unavailable`, which the store of what was written gives when
/// it does not know the outcome, and the server's passed deadline or fault,
/// which may follow a finished write.
fn unsettled(code: ApiCode, unavailable: ApiCode) -> bool {
    code == unavailable || matches!(code, ApiCode::ServerDeadline | ApiCode::ServerFault)
}

/// The recovery of [`SharingFailed::Unreachable`]: run the command again,
/// or, after a write that may have happened, check `flare shares` first, or
/// repeat the keyed write with its key.
pub(super) fn retry(next: &NextRun) -> Recovery {
    match next {
        NextRun::Clean | NextRun::MaybeDone => Recovery::Retry,
        NextRun::CheckShares => check_shares(),
        NextRun::Repeat(call) => Recovery::Run(Call::clone(call)),
    }
}

impl Failed {
    /// The same failure for a command that writes a share or a version. A
    /// request that may have reached the server, whose answer flare could
    /// not read or did not get, or that the server answered with a code that
    /// leaves the write's outcome open (`unsettled`), may have made the share
    /// or the version, so its recovery checks `flare shares` before the
    /// command runs again.
    pub(crate) fn after_a_write(mut self) -> Self {
        match &mut self {
            Self::Sharing(
                SharingFailed::BadAnswer { next, .. } | SharingFailed::Unreachable { next, .. },
            ) if *next == NextRun::MaybeDone => *next = NextRun::CheckShares,
            Self::Refused(refused) if unsettled(refused.code, ApiCode::SharesUnavailable) => {
                refused.maybe_written = true;
            }
            _ => {}
        }
        self
    }

    /// The same failure for a write that takes a key, such as `flare
    /// comment` or `flare reply` with a key flare drew. A request that may
    /// have reached the server, as [`Failed::after_a_write`] lists, with
    /// `comments::unavailable` for the store's code, may have made the
    /// comment, so its recovery is `again`: the same command with the key
    /// the failed run sent, which gets the first comment back in place of
    /// making a second.
    pub(crate) fn after_a_keyed_write(mut self, again: Call) -> Self {
        match &mut self {
            Self::Sharing(
                SharingFailed::BadAnswer { next, .. } | SharingFailed::Unreachable { next, .. },
            ) if *next == NextRun::MaybeDone => *next = NextRun::Repeat(Box::new(again)),
            Self::Refused(refused) if unsettled(refused.code, ApiCode::CommentsUnavailable) => {
                refused.again = Some(Box::new(again));
            }
            _ => {}
        }
        self
    }
}
