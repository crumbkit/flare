//! `DELETE /api/shares/{id}`: the owner deletes a share.
//!
//! The handler checks that the caller owns the share and marks it, then
//! finishes the delete on a task that the app keeps, so a delete that
//! outlasts its request still ends while the server runs. The handler
//! waits for the task until 2 seconds before the request's limit. A delete
//! that ended answers 200 with what it removed, and one still running
//! answers 202 with `finished` false. A share's delete runs once at a
//! time: a request for a share whose delete runs answers 202 and starts no
//! other. A step that fails answers `flare::shares::deleting`, because the
//! share keeps its mark. A server that stops first aborts the task, and the
//! share keeps its mark, so nobody can read it until the owner or `flare
//! files sweep` finishes the delete.
//!
//! The task logs one line naming the share id and the counts, and no title
//! or address, and writes the `SharesDeleted` metric line. A delete that a
//! store, a server stop or a panic cuts off logs one line naming the share
//! id. A process that is killed or frozen first logs nothing, and neither
//! does a mark that got no answer from the store.

use super::super::Ctx;
use crate::metrics::Event;
use crate::sharing::{Answer, Refusal, share_id};
use crate::sign_in::HostedSignIn;
use crate::tasks;
use flare_auth_oidc::Clock as OidcClock;
use flare_contract::{ApiCode, ShareDeleted};
use flare_core::{Deleted, Principal, ShareError, ShareId, Timestamp};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long before the request's limit the handler stops waiting for the
/// delete and answers.
const ANSWER_MARGIN: Duration = Duration::from_secs(2);

/// The claim of the one delete of a share that runs, which ends when the
/// delete's task ends or is aborted.
struct Running {
    deleting: Arc<Mutex<HashSet<ShareId>>>,
    share: ShareId,
    /// Whether the delete ran to its end, with or without an error. A claim
    /// that is dropped before then logs that the delete was cut off.
    ended: bool,
}

impl Running {
    /// The claim on `share`, or `None` while another delete holds it.
    fn claim(deleting: &Arc<Mutex<HashSet<ShareId>>>, share: &ShareId) -> Option<Self> {
        let claimed = flare_core::lock::recovered(deleting).insert(share.clone());
        claimed.then(|| Self {
            deleting: Arc::clone(deleting),
            share: share.clone(),
            ended: false,
        })
    }

    /// Releases the claim of a delete that ended.
    fn end(mut self) {
        self.ended = true;
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        flare_core::lock::recovered(&self.deleting).remove(&self.share);
        if !self.ended {
            stopped(&self.share);
        }
    }
}

/// Logs that the delete of `share` stopped before it finished.
fn stopped(share: &ShareId) {
    tracing::warn!(
        share = %share,
        "a delete of a share stopped; the share stays unreadable until it is finished"
    );
}

/// Deletes share `name` for `who` at `now`.
pub(super) async fn run<K, H>(
    ctx: &Ctx<'_, K, H>,
    who: &Principal,
    name: &str,
    now: Timestamp,
) -> Answer
where
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let shared = ctx.shared;
    let api = shared
        .sharing
        .clone()
        .ok_or(Refusal::from(ApiCode::SharesUnavailable))?;
    let id = share_id(name)?;
    let mark = api.begin_delete(who, &id, now).await?;
    let Some(running) = Running::claim(&shared.deleting, &id) else {
        return answer(&id, false, Deleted::default());
    };
    let (send, receive) = tokio::sync::oneshot::channel();
    let metrics = shared.metrics;
    let clock = Arc::clone(&shared.clock);
    shared.deletes.spawn(async move {
        let finished = api.finish_delete(&mark).await;
        match &finished {
            Ok(deleted) => {
                tracing::info!(
                    share = %mark.share(),
                    items = deleted.items,
                    files = deleted.files,
                    "deleted a share"
                );
                metrics.record(Event::ShareDeleted, clock.wall());
            }
            // Another delete of the share finished it first.
            Err(ShareError::NotFound) => {}
            Err(_) => stopped(mark.share()),
        }
        running.end();
        // The request may have answered and gone.
        let _ = send.send(finished);
    });
    let wait =
        flare_core::deadline::remaining(shared.limits.request_time).saturating_sub(ANSWER_MARGIN);
    match tasks::within(wait, receive).await {
        Some(Ok(Ok(deleted))) => answer(&id, true, deleted),
        Some(Ok(Err(ShareError::NotFound))) => answer(&id, true, Deleted::default()),
        Some(_) => Err(Refusal {
            share: Some(id.to_string()),
            ..Refusal::from(ApiCode::ShareDeleting)
        }),
        None => answer(&id, false, Deleted::default()),
    }
}

/// The answer for the delete of `id`: 200 with what it removed once it
/// `finished`, or 202.
fn answer(id: &ShareId, finished: bool, deleted: Deleted) -> Answer {
    let body = ShareDeleted {
        id: id.to_string(),
        items_deleted: deleted.items,
        files_deleted: deleted.files,
        finished,
    };
    let status = if finished { 200 } else { 202 };
    serde_json::to_string(&body)
        .map(|text| (status, Some(text)))
        .map_err(|_| ApiCode::SharesUnavailable.into())
}
