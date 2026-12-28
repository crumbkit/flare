//! The typed calls of `flare activity` and `flare shares` that the
//! recoveries and the next steps of those commands name, and the typed
//! call that replaces the API's hint for a refusal.

use crumbkit::{Call, Recovery, Then};
use flare_contract::ApiCode;
use flare_core::ShareId;

/// The repair for an image that is too large for flare or for one upload,
/// after which the same `flare share` runs again.
pub(super) const SMALLER_IMAGE: &str =
    "make the image smaller, such as by saving a screenshot as JPEG";

/// `flare activity` with each of `flares` in the order given, or with a
/// placeholder when there are none.
pub(crate) fn activity_call(flares: &[ShareId]) -> Call {
    let call = Call::new(&["activity"]);
    if flares.is_empty() {
        return call.arg("flares");
    }
    flares
        .iter()
        .fold(call, |call, flare| call.value("flares", flare.as_str()))
}

/// `flare shares`, with `--with-me` when `with_me` holds.
pub(crate) fn shares_call(with_me: bool) -> Call {
    let call = Call::new(&["shares"]);
    if with_me { call.flag("with_me") } else { call }
}

impl super::Refused {
    /// The typed call that replaces the API's hint for `partly_shared` and
    /// the two `bad_cursor` codes, whose hints name `flare grant`, `flare
    /// activity` and `flare shares` in prose for API callers, and the
    /// `flare teams list` call that a missing team recovers with, the
    /// `flare teams add` call that a transfer to a non-member recovers with,
    /// the `flare teams delete` call an owner who cannot leave runs, and the
    /// `flare teams remove` call that leaves the team through which a reader
    /// who cannot leave a flare reads it, after the warning that leaving the
    /// team ends the reader's access to everything else shared with it. A
    /// file the server refuses as too large, too slow to arrive or not UTF-8
    /// makes its repair and then runs the same command again, a share or
    /// comment thread that is full moves to a new `flare share`, where the
    /// API's hints say "share again" in prose, and a person at their own
    /// comment limit edits one of their comments with `flare comment-edit`.
    /// An owner whose delete has not finished runs `flare delete` again.
    /// A server that lacks the command's path or method is checked first,
    /// and after a passed deadline or a fault the same command runs again,
    /// unless `Failed::after_a_write` or `Failed::after_a_keyed_write`
    /// marked it as a write that must not run twice. Every other code gives
    /// `None`. crumbkit renders the call against flare's commands, so a
    /// renamed command or flag fails the tests in place of printing a stale
    /// command.
    pub(super) fn typed_call(&self) -> Option<Recovery> {
        match self.code {
            ApiCode::PartlyShared => {
                let grant = Call::new(&["grant"]);
                let grant = match &self.share {
                    Some(share) => grant.value("id", share.as_str()),
                    None => grant.arg("id"),
                };
                Some(Recovery::Run(grant.arg("with").arg("re")))
            }
            ApiCode::BadCursor => Some(Recovery::Run(activity_call(&self.flares))),
            ApiCode::SharesBadCursor => Some(Recovery::Run(shares_call(self.with_me))),
            ApiCode::TeamNotFound => Some(Recovery::Run(Call::new(&["teams", "list"]))),
            ApiCode::TeamNotAMember => Some(Recovery::Run(
                Call::new(&["teams", "add"]).arg("name").arg("with"),
            )),
            ApiCode::TeamOwnerCannotLeave => Some(Recovery::Run(
                Call::new(&["teams", "delete"]).arg("name").flag("yes"),
            )),
            // Leaving the team ends every other share the team gives, so
            // the recovery says so first, and the command keeps the
            // question `flare teams remove` asks without `--yes`.
            ApiCode::GrantThroughTeam => Some(Recovery::after(
                "note that leaving the team also ends your access to everything else shared with it",
                Then::Run(Call::new(&["teams", "remove"]).arg("name").arg("with")),
            )),
            ApiCode::ImageTooLarge => Some(Recovery::after(SMALLER_IMAGE, Then::Retry)),
            ApiCode::TooManyPixels => Some(Recovery::after("scale the image down", Then::Retry)),
            ApiCode::HtmlTooLarge => Some(Recovery::after(
                "make the file smaller, such as by inlining fewer or smaller assets",
                Then::Retry,
            )),
            ApiCode::UploadTooLarge => Some(Recovery::after(
                "make the file or its images smaller",
                Then::Retry,
            )),
            ApiCode::SlowBody => Some(Recovery::after(
                "use a faster connection, or make the file or its images smaller",
                Then::Retry,
            )),
            ApiCode::NotFound | ApiCode::MethodNotAllowed => Some(Recovery::after(
                "check that the server runs flare with the share API, in a version no older than this flare",
                Then::Retry,
            )),
            ApiCode::ServerDeadline | ApiCode::ServerFault => Some(Recovery::Retry),
            ApiCode::HtmlNotUtf8 => Some(Recovery::after("save the file as UTF-8", Then::Retry)),
            ApiCode::TooManyVersions | ApiCode::VersionKindChanged | ApiCode::TooManyComments => {
                Some(Recovery::Run(Call::new(&["share"]).arg("file")))
            }
            ApiCode::TooManyYourComments => Some(Recovery::Run(
                Call::new(&["comment-edit"]).arg("comment").arg("body"),
            )),
            ApiCode::ShareDeleting => {
                let delete = Call::new(&["delete"]);
                Some(Recovery::Run(match &self.share {
                    Some(share) => delete.value("id", share.as_str()),
                    None => delete.arg("id"),
                }))
            }
            _ => None,
        }
    }
}
