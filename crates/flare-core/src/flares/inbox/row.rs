//! The reads of one Inbox row: the share opened again, its newest
//! comments, the newest response the caller can open, and the flares it
//! responds to that the caller owns.

use super::{Fresh, InboxRow, MAX_COUNTED};
use crate::auth::Principal;
use crate::flares::{FlareError, Flares};
use crate::name::PrincipalId;
use crate::response::{IndexEntry, Reader};
use crate::seen::SeenMark;
use crate::share::{Share, ShareId};
use crate::sharing::{ShareError, SharedWithMe};
use crate::store::{CommentStore, CursorStore, GrantStore, ResponseStore, ShareStore};
use crate::teams::{Group, Teams};
use std::collections::{HashMap, HashSet};

/// The newest index entries of one reader on one flare that a row
/// examines for the newest response the caller can open. An entry whose
/// response the caller cannot open, or that the caller owns, is passed
/// over, so a row whose eight newest entries are all of those shows no new
/// response.
const ENTRIES_READ: usize = 8;

impl<S: ShareStore, G: GrantStore, R: ResponseStore, C: CommentStore, U: CursorStore, T: Teams, K>
    Flares<S, G, R, C, U, T, K>
{
    /// The row of `entry` for `who`, whose id is `person` and whose marker
    /// on it is `mark`, or `None` when `who` can no longer open it.
    pub(super) async fn row(
        &self,
        who: &Principal,
        person: &PrincipalId,
        entry: SharedWithMe,
        mark: Option<SeenMark>,
        owned: &HashMap<ShareId, Share>,
    ) -> Result<Option<InboxRow>, FlareError> {
        let id = entry.share.id().clone();
        let opened = match self.shares.open(who, &id, None).await {
            Ok(opened) => opened,
            Err(ShareError::NotFound | ShareError::VersionNotFound) => return Ok(None),
            Err(other) => return Err(FlareError::Share(other)),
        };
        let share = opened.share;
        let mut activity = entry
            .granted
            .max(share.created())
            .max(opened.version.created());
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
        let mut readers = vec![Reader::Person(person.clone())];
        readers.extend(
            entry
                .groups
                .iter()
                .filter(|group| matches!(group, Group::Team(_)))
                .cloned()
                .map(Reader::Group),
        );
        let response = self.newest_response(who, person, &id, &readers).await?;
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

    /// The newest entry of `readers` on `flare` whose response the caller
    /// can open and does not own, among each reader's newest
    /// [`ENTRIES_READ`].
    async fn newest_response(
        &self,
        who: &Principal,
        person: &PrincipalId,
        flare: &ShareId,
        readers: &[Reader],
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
        for entry in entries {
            if !tried.insert(entry.response.clone()) {
                continue;
            }
            match self.shares.readable(who, &entry.response).await {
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
