//! The reads of one Inbox row: the caller's standing in the share checked
//! again, the time of its latest version, its newest comments, the newest
//! response the caller can open, and the flares it responds to that the
//! caller owns.

use super::{Fresh, InboxRow, MAX_COUNTED};
use crate::auth::Principal;
use crate::flares::{FlareError, Flares};
use crate::person::PersonId;
use crate::response::{IndexEntry, Reader};
use crate::seen::SeenMark;
use crate::share::{Share, ShareId, ShareVersion};
use crate::sharing::{CallerTeams, ShareError, SharedWithMe};
use crate::store::{
    CommentStore, CursorStore, GrantStore, ResponseStore, ShareStore, ShareStoreError,
};
use crate::teams::{Group, Teams};
use crate::time::Timestamp;
use std::collections::{HashMap, HashSet};

/// The newest index entries of one reader on one flare that a row reads,
/// in one store read, for the newest response the caller can open. An
/// entry whose response the caller owns is passed over with no read, so a
/// row whose 32 newest entries of the caller and of each team are all the
/// caller's own shows no new response.
const ENTRIES_READ: usize = 32;

/// The most responses that a row checks the caller can open, newest
/// first, after the ones the caller owns are passed over. Each check reads
/// the response's share and the caller's grant on it, and, when the
/// caller holds no grant of their own, the share's grants and the
/// caller's teams. An index entry names a response its reader could open
/// when the entry was written, so the first check normally answers. A row
/// whose two newest such responses are both closed to the caller, as
/// after the caller left the team that read them, shows no new response.
const RESPONSES_CHECKED: usize = 2;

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
    /// The row of `entry` for `who`, whose id is `person`, whose active
    /// teams are `teams` and whose marker on it is `mark`, or `None` when
    /// `who` can no longer open it.
    pub(super) async fn row(
        &self,
        who: &Principal,
        person: &PersonId,
        teams: &CallerTeams,
        entry: SharedWithMe,
        mark: Option<SeenMark>,
        owned: &HashMap<ShareId, Share>,
    ) -> Result<Option<InboxRow>, FlareError> {
        let share = entry.share;
        let id = share.id().clone();
        match self.shares.still_readable(who, &share, teams).await {
            Ok(_) => {}
            Err(ShareError::NotFound) => return Ok(None),
            Err(other) => return Err(FlareError::Share(other)),
        }
        let Some(published) = self.published(&share).await? else {
            return Ok(None);
        };
        let mut activity = entry.granted.max(published);
        let comments = self
            .comments
            .latest(&id, MAX_COUNTED)
            .await
            .map_err(|_| FlareError::CommentsUnavailable)?;
        let live: Vec<_> = comments
            .iter()
            .filter(|comment| !comment.is_deleted())
            .collect();
        if let Some(newest) = live.first() {
            activity = activity.max(newest.created);
        }
        let fresh_comments = mark.map_or(0, |mark| {
            live.iter()
                .filter(|comment| &comment.author != person && comment.position > mark.position)
                .count()
        });
        let mut readers = vec![Reader::Person(person.clone().into_principal())];
        readers.extend(
            entry
                .groups
                .iter()
                .filter(|group| matches!(group, Group::Team(_)))
                .cloned()
                .map(Reader::Group),
        );
        let response = self
            .newest_response(who, person, teams, &id, &readers, owned)
            .await?;
        if let Some(response) = &response {
            activity = activity.max(response.at);
        }
        let new = match mark {
            None => Some(Fresh::Share),
            Some(mark)
                if response
                    .as_ref()
                    .is_some_and(|it| it.position > mark.position) =>
            {
                Some(Fresh::Response)
            }
            Some(_) if fresh_comments > 0 => Some(Fresh::Comments(fresh_comments)),
            Some(mark) if share.latest() > mark.version => Some(Fresh::Version),
            Some(_) => None,
        };
        Ok(Some(InboxRow {
            responds_to: self.responds_to(&id, owned).await?,
            share,
            role: entry.role,
            direct: entry.direct,
            groups: entry.groups,
            new,
            comments: live.len(),
            activity,
        }))
    }

    /// When the latest version of `share` was published, or `None` when it
    /// is gone. Version 1 is published when the share is made, so only a
    /// later version is read. A version read holds the whole document, up
    /// to 256 KiB, which is the largest single read of a row.
    async fn published(&self, share: &Share) -> Result<Option<Timestamp>, FlareError> {
        if share.latest() == ShareVersion::first() {
            return Ok(Some(share.created()));
        }
        match self
            .shares
            .share_store()
            .version(share.id(), share.latest())
            .await
        {
            Ok(version) => Ok(Some(version.created().max(share.created()))),
            Err(ShareStoreError::NotFound) => Ok(None),
            Err(_) => Err(FlareError::Share(ShareError::Unavailable)),
        }
    }

    /// The newest entry of `readers` on `flare` whose response the caller
    /// can open and does not own, among each reader's newest
    /// [`ENTRIES_READ`]. A response in `owned` is passed over with no read,
    /// and at most [`RESPONSES_CHECKED`] of the others are checked.
    async fn newest_response(
        &self,
        who: &Principal,
        person: &PersonId,
        teams: &CallerTeams,
        flare: &ShareId,
        readers: &[Reader],
        owned: &HashMap<ShareId, Share>,
    ) -> Result<Option<IndexEntry>, FlareError> {
        let mut entries = Vec::new();
        for reader in readers {
            entries.extend(
                self.responses
                    .latest_visible(reader, flare, ENTRIES_READ)
                    .await
                    .map_err(|_| FlareError::ResponsesUnavailable)?,
            );
        }
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.position));
        let mut tried: HashSet<ShareId> = HashSet::new();
        let unowned = entries
            .into_iter()
            .filter(|entry| !owned.contains_key(&entry.response))
            .filter(|entry| tried.insert(entry.response.clone()))
            .take(RESPONSES_CHECKED);
        for entry in unowned {
            match self.shares.readable_with(who, &entry.response, teams).await {
                Ok((response, _)) if response.owner() != person => return Ok(Some(entry)),
                Ok(_) | Err(ShareError::NotFound) => {}
                Err(other) => return Err(FlareError::Share(other)),
            }
        }
        Ok(None)
    }

    /// The flares in `owned` that `flare` responds to, oldest link first.
    async fn responds_to(
        &self,
        flare: &ShareId,
        owned: &HashMap<ShareId, Share>,
    ) -> Result<Vec<Share>, FlareError> {
        if owned.is_empty() {
            return Ok(Vec::new());
        }
        let links = self
            .responses
            .of_response(flare)
            .await
            .map_err(|_| FlareError::ResponsesUnavailable)?;
        Ok(links
            .iter()
            .filter_map(|link| owned.get(&link.flare).cloned())
            .collect())
    }
}
