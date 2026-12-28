//! [`Flares::inbox`]: every share granted to the caller, directly or
//! through an active team, newest activity first, each saying what is new
//! to the caller since they last opened it. [`Flares::mark_seen`] stores
//! what the caller's reading page showed, which is what "last opened"
//! means.
//!
//! The Inbox reads the caller's shared-with-me list (shares open to
//! everyone signed in are left out), the caller's seen markers in batches
//! of [`MAX_SEEN_BATCH`](crate::MAX_SEEN_BATCH), and the shares the caller
//! owns, and then the caller's active teams once for every check that
//! follows. Then, for each share, at most [`MAX_READS_AT_ONCE`] shares at
//! a time, it checks the caller's standing in the listed share again, so a
//! share the caller lost since the list was read is left out, reads the
//! time of its latest version when that is not version 1, and reads the
//! share's newest [`MAX_COUNTED`] comments, the newest index entries of
//! the caller and of each team the share was granted to the caller
//! through, and the flares the share responds to.
//!
//! A row is new when the caller has no marker on it ([`Fresh::Share`]), or
//! since the marker a response the caller can open arrived
//! ([`Fresh::Response`]), someone else commented ([`Fresh::Comments`]), or
//! a newer version was published ([`Fresh::Version`]), in that order of
//! precedence. The caller's own comments and responses never make a row
//! new. Any failed read fails the whole call, so a row is never shown as
//! seen because a read did not answer.

mod row;
mod together;

use super::{FlareError, Flares, flare_refused};
use crate::auth::Principal;
use crate::grant::Role;
use crate::response::Position;
use crate::seen::SeenMark;
use crate::share::{Share, ShareId, ShareVersion};
use crate::store::{
    CommentStore, CursorStore, GrantStore, ResponseStore, SeenStore, SeenStoreError, ShareStore,
};
use crate::teams::{Group, Teams};
use crate::time::Timestamp;
use std::collections::HashMap;
use together::together;

/// The most comments and replies of one share that a row counts, newest
/// first. A row whose count reaches it has at least that many.
pub const MAX_COUNTED: usize = 51;

/// The most shares whose reads one Inbox call runs at once.
pub const MAX_READS_AT_ONCE: usize = 16;

/// What is new on a row since the caller last opened its share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Fresh {
    /// The caller has never opened the share.
    Share,
    /// A response the caller can open, by someone else, arrived.
    Response,
    /// This many comments and replies by others arrived, counted among
    /// the share's newest [`MAX_COUNTED`].
    Comments(usize),
    /// A version newer than the one the caller opened exists.
    Version,
}

/// One share in the caller's Inbox.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct InboxRow {
    /// The share, as it is now.
    pub share: Share,
    /// The caller's role on it.
    pub role: Role,
    /// Whether a grant names the caller.
    pub direct: bool,
    /// The teams the share was granted to the caller through.
    pub groups: Vec<Group>,
    /// What is new since the caller last opened it, or `None`.
    pub new: Option<Fresh>,
    /// The comments and replies that are not deleted, counted among the
    /// share's newest [`MAX_COUNTED`].
    pub comments: usize,
    /// The flares the caller owns that the share responds to.
    pub responds_to: Vec<Share>,
    /// The latest of the grant, the latest version, the newest comment and
    /// the newest response the caller can open.
    pub activity: Timestamp,
}

/// The caller's Inbox.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Inbox {
    /// The rows, newest activity first.
    pub rows: Vec<InboxRow>,
    /// Whether more shares are granted to the caller than the
    /// [`MAX_LISTED`](crate::MAX_LISTED) most recently granted that the
    /// Inbox lists.
    pub more: bool,
}

impl<
    S: ShareStore,
    G: GrantStore,
    R: ResponseStore,
    C: CommentStore,
    U: CursorStore,
    T: Teams,
    K,
    P,
> Flares<S, G, R, C, U, T, K, P>
{
    /// The head of the activity sequence: every response link, index entry
    /// and comment event at or below it is visible to a read.
    ///
    /// # Errors
    ///
    /// Returns [`FlareError::ResponsesUnavailable`].
    pub async fn activity_head(&self) -> Result<Position, FlareError> {
        self.responses
            .head()
            .await
            .map_err(|_| FlareError::ResponsesUnavailable)
    }

    /// Stores in `seen` that the caller's page showed `flare` at
    /// `position` and `version`, and answers the marker held after. A
    /// position above the head is taken as the head, and a version above
    /// the latest as the latest. The marker never moves back.
    ///
    /// # Errors
    ///
    /// Before any write: [`FlareError::NotFound`] when the caller cannot
    /// open `flare`, as for a missing flare, [`FlareError::Share`] and
    /// [`FlareError::ResponsesUnavailable`]. Then [`FlareError::NotFound`]
    /// when the seen store answers that the flare does not exist or is
    /// being deleted, and [`FlareError::SeenUnavailable`], after which the
    /// outcome is unknown and a repeat gives the same marker.
    pub async fn mark_seen<V: SeenStore>(
        &self,
        who: &Principal,
        flare: &ShareId,
        position: Position,
        version: ShareVersion,
        seen: &V,
        at: Timestamp,
    ) -> Result<SeenMark, FlareError> {
        let person = self.person_id(who)?;
        let (share, _) = self
            .shares
            .readable(who, flare)
            .await
            .map_err(flare_refused)?;
        let head = self.activity_head().await?;
        let mark = SeenMark::new(position.min(head), version.min(share.latest()), at);
        seen.mark(&person, flare, mark)
            .await
            .map_err(|refused| match refused {
                SeenStoreError::ShareMissingOrDeleting => FlareError::NotFound,
                _ => FlareError::SeenUnavailable,
            })
    }

    /// The caller's Inbox, with what is new to them by the markers in
    /// `seen`.
    ///
    /// # Errors
    ///
    /// Returns [`FlareError::Share`] with [`ShareError::NoPerson`] or
    /// [`ShareError::Unavailable`](crate::ShareError::Unavailable),
    /// [`FlareError::SeenUnavailable`],
    /// [`FlareError::CommentsUnavailable`] and
    /// [`FlareError::ResponsesUnavailable`]. Any failure fails the whole
    /// call.
    ///
    /// [`ShareError::NoPerson`]: crate::ShareError::NoPerson
    pub async fn inbox<V: SeenStore>(
        &self,
        who: &Principal,
        seen: &V,
    ) -> Result<Inbox, FlareError> {
        let person = self.person_id(who)?;
        let listed = self
            .shares
            .shared_with_me(who, false)
            .await
            .map_err(FlareError::Share)?;
        let more = listed.truncated();
        let entries = listed.into_items();
        let ids: Vec<ShareId> = entries
            .iter()
            .map(|entry| entry.share.id().clone())
            .collect();
        let marks = seen
            .get_many(&person, &ids)
            .await
            .map_err(|_| FlareError::SeenUnavailable)?;
        let owned: HashMap<ShareId, Share> = self
            .shares
            .mine(who)
            .await
            .map_err(FlareError::Share)?
            .into_items()
            .into_iter()
            .map(|share| (share.id().clone(), share))
            .collect();
        // The teams are read after the list, so a team the caller left
        // while the list was read refuses its rows.
        let teams = self
            .shares
            .caller_teams(who)
            .await
            .map_err(FlareError::Share)?;
        let reads = entries
            .into_iter()
            .zip(marks)
            .map(|(entry, mark)| self.row(who, &person, &teams, entry, mark, &owned))
            .collect();
        let mut rows = Vec::with_capacity(ids.len());
        for answer in together(reads, MAX_READS_AT_ONCE).await {
            rows.extend(answer?);
        }
        rows.sort_by(|one, two| {
            two.activity
                .cmp(&one.activity)
                .then_with(|| one.share.id().as_str().cmp(two.share.id().as_str()))
        });
        Ok(Inbox { rows, more })
    }
}
