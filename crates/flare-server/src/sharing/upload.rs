//! A share or a new version sent with its images or as an HTML file, and
//! the one create and the one publish that every share and version takes,
//! in `commit.rs`.
//!
//! The upload first checks the caller's right to create or publish and
//! the recipients, which write nothing, so a caller without the right
//! never takes the decode slot. [`prepare`](prepare::prepare) then checks
//! every image before any file is put. The upload draws the share id and
//! one random file id per image, and puts the files one at a time,
//! recording each id before its put. It then commits the share or the version with the image table,
//! unless 5 minutes have passed since the upload started.
//!
//! | Outcome | The files it sent |
//! | --- | --- |
//! | The commit is written | Kept; the version lists them |
//! | A put is refused, the commit is refused, or the 5 minutes pass | Deleted before the answer |
//! | The share id is taken | Deleted, and the upload draws again, at most 3 times |
//! | The commit's outcome is unknown, or it wrote the share and a grant failed | Kept; a version may list them |
//! | The process stops part way | Kept; the sweep deletes those no version lists after 30 minutes |
//!
//! A delete that fails logs one warning with the share id and file ids,
//! and the upload still answers its first refusal; the sweep deletes what
//! is left.

mod commit;
mod html;
mod prepare;
#[cfg(test)]
mod tests;

pub(super) use commit::Payload;
pub(crate) use prepare::prepare;

use super::convert::share_error;
use super::run::share_id;
use super::tokens::random_id;
use super::{Answer, Refusal, Sharing, check_share, check_version};
use crate::clock::Clock;
use flare_contract::{ApiCode, ShareRequest, VersionRequest};
use flare_core::{
    CommentStore, Creators, CursorStore, FileStore, FlareError, GrantStore, Group, NewFlare,
    Person, Principal, RecipientStore, Recipients, ResponseStore, ShareContent, ShareError,
    ShareId, ShareStore, ShareTitle, Teams, Timestamp, TokenStore,
};
use hyper::body::Bytes;
use std::fmt;
use std::time::{Duration, Instant};

/// How many times a create draws a new share id after `IdTaken`.
pub(super) const DRAWS: usize = 3;

/// How long after its start an upload may still commit.
pub(crate) const COMMIT_WINDOW: Duration = Duration::from_secs(5 * 60);

/// One image part of an upload: its path as the Markdown wrote it, and
/// its bytes. Its `Debug` output gives only the sizes.
#[derive(Clone)]
pub(crate) struct ImagePart {
    pub(crate) path: String,
    pub(crate) bytes: Bytes,
}

impl fmt::Debug for ImagePart {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "ImagePart(<{} byte path>, <{} bytes>)",
            self.path.len(),
            self.bytes.len()
        )
    }
}

/// A share or a version sent as `multipart/form-data`.
#[derive(Debug)]
pub(crate) enum Upload {
    /// `POST /api/shares` with images.
    Create(ShareRequest, Vec<ImagePart>),
    /// `POST /api/shares/{id}/versions` with images.
    Publish(String, VersionRequest, Vec<ImagePart>),
    /// `POST /api/shares` with the file of an HTML share.
    CreateHtml(ShareRequest, Bytes),
    /// `POST /api/shares/{id}/versions` with the file of an HTML share.
    PublishHtml(String, VersionRequest, Bytes),
}

/// The answer of an upload, and whether a delete of a file it sent
/// failed, which the handler counts.
#[derive(Debug)]
pub(crate) struct Uploaded {
    pub(crate) answer: Answer,
    pub(crate) cleanup_failed: bool,
}

/// What a commit did with the files an upload sent.
pub(super) enum Settle {
    /// Keep them: the commit wrote them into a version, or may have.
    Keep,
    /// Delete them: nothing lists them.
    Delete,
}

/// The [`Settle`] of a create that failed with `error`. A taken id is
/// handled before this.
pub(super) fn settle_create(error: &FlareError) -> Settle {
    match error {
        FlareError::PartlyShared { .. } | FlareError::Share(ShareError::Unavailable) => {
            Settle::Keep
        }
        _ => Settle::Delete,
    }
}

/// The refusal when an upload's 5 minutes have passed, or a file store
/// refused a put.
pub(super) fn unavailable() -> Refusal {
    ApiCode::SharesUnavailable.into()
}

/// When a create or a publish started, and the clocks it is judged by.
pub(super) struct Timing<'a> {
    /// The wall-clock time that the share or the version records.
    pub(super) now: Timestamp,
    clock: &'a dyn Clock,
    started: Instant,
}

impl<'a> Timing<'a> {
    /// A create or a publish that starts now, as `clock` reads it.
    pub(super) fn starting(now: Timestamp, clock: &'a dyn Clock) -> Self {
        Self {
            now,
            clock,
            started: clock.now(),
        }
    }

    /// Whether it may no longer commit: [`COMMIT_WINDOW`] has passed.
    pub(super) fn late(&self) -> bool {
        self.clock.now().saturating_duration_since(self.started) >= COMMIT_WINDOW
    }
}

/// What a create builds for each share id it draws: the title, the
/// content, and the people, groups and flares the request names.
pub(super) struct Draft {
    title: ShareTitle,
    content: ShareContent,
    with: Vec<Person>,
    groups: Vec<Group>,
    re: Vec<ShareId>,
}

impl Draft {
    /// The flare with share id `id`.
    pub(super) fn flare(&self, id: ShareId) -> NewFlare {
        NewFlare::new(
            id,
            self.title.clone(),
            self.content.clone(),
            self.with.clone(),
            self.re.clone(),
        )
        .with_groups(self.groups.clone())
    }
}

impl<S, G, R, C, U, T, X, M, K, F, E, P, A> Sharing<S, G, R, C, U, T, X, M, K, F, E, P, A>
where
    S: ShareStore,
    G: GrantStore,
    R: ResponseStore,
    C: CommentStore,
    U: CursorStore,
    T: TokenStore,
    X: Recipients,
    M: Teams,
    K: Creators,
    P: RecipientStore,
    F: FileStore,
{
    /// Runs one upload of `who`, which started when `clock` first reads.
    pub(super) async fn uploaded(
        &self,
        who: &Principal,
        upload: Upload,
        now: Timestamp,
        clock: &dyn Clock,
    ) -> Uploaded {
        let timing = Timing::starting(now, clock);
        let mut cleanup_failed = false;
        let failed = &mut cleanup_failed;
        let answer = match upload {
            Upload::Create(request, parts) => {
                self.create_upload(who, request, parts, &timing, failed)
                    .await
            }
            Upload::CreateHtml(request, file) => {
                self.create_html(who, request, file, &timing, failed).await
            }
            Upload::PublishHtml(id, request, file) => {
                self.publish_html(who, &id, request, file, &timing, failed)
                    .await
            }
            Upload::Publish(id, request, parts) => {
                self.publish_upload(who, &id, request, parts, &timing, failed)
                    .await
            }
        };
        Uploaded {
            answer,
            cleanup_failed,
        }
    }

    /// What a create of `request` builds, with `title` and `content`: the
    /// people and groups it names, resolved, and the flares it responds
    /// to.
    pub(super) async fn draft(
        &self,
        request: &ShareRequest,
        title: ShareTitle,
        content: ShareContent,
    ) -> Result<Draft, Refusal> {
        let (with, groups) = self.named(&request.with).await?;
        let re = request
            .re
            .iter()
            .map(|text| share_id(text))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Draft {
            title,
            content,
            with,
            groups,
            re,
        })
    }

    /// A share sent as JSON, with no images.
    pub(super) async fn create(
        &self,
        who: &Principal,
        request: ShareRequest,
        timing: &Timing<'_>,
    ) -> Answer {
        let (title, text) = check_share(&request)?;
        let draft = self
            .draft(&request, title, ShareContent::Document(text))
            .await?;
        let payload = Payload::none();
        let mut cleanup_failed = false;
        let first = new_share_id()?;
        let flare = |id| draft.flare(id);
        self.create_share(who, flare, &payload, first, timing, &mut cleanup_failed)
            .await
    }

    /// A version sent as JSON, with no images.
    pub(super) async fn publish(
        &self,
        who: &Principal,
        id: &str,
        request: VersionRequest,
        timing: &Timing<'_>,
    ) -> Answer {
        let id = share_id(id)?;
        let text = check_version(&request)?;
        // This does less than an idempotent publish would: it takes no key,
        // so a client that repeats a post whose answer was lost writes a
        // second version with the same content. The owner finds the number
        // with `flare shares`. A key would need a column in every store.
        let content = ShareContent::Document(text);
        let mut cleanup_failed = false;
        let payload = Payload::none();
        self.publish_share(who, &id, content, &payload, timing, &mut cleanup_failed)
            .await
    }

    async fn create_upload(
        &self,
        who: &Principal,
        request: ShareRequest,
        parts: Vec<ImagePart>,
        timing: &Timing<'_>,
        cleanup_failed: &mut bool,
    ) -> Answer {
        let (title, text) = check_share(&request)?;
        let markdown = text.as_str().to_owned();
        let draft = self
            .draft(&request, title, ShareContent::Document(text))
            .await?;
        let first = new_share_id()?;
        self.flares
            .may_share(who, &draft.flare(first.clone()))
            .await
            .map_err(super::convert::flare_error)?;
        let payload = Payload::Images(prepare(&markdown, parts).await?);
        let flare = |id| draft.flare(id);
        self.create_share(who, flare, &payload, first, timing, cleanup_failed)
            .await
    }

    async fn publish_upload(
        &self,
        who: &Principal,
        id: &str,
        request: VersionRequest,
        parts: Vec<ImagePart>,
        timing: &Timing<'_>,
        cleanup_failed: &mut bool,
    ) -> Answer {
        let id = share_id(id)?;
        let text = check_version(&request)?;
        let shares = self.flares.shares();
        shares.may_publish(who, &id).await.map_err(share_error)?;
        let payload = Payload::Images(prepare(text.as_str(), parts).await?);
        let content = ShareContent::Document(text);
        self.publish_share(who, &id, content, &payload, timing, cleanup_failed)
            .await
    }
}

/// A new random share id.
pub(super) fn new_share_id() -> Result<ShareId, Refusal> {
    random_id()
        .map(ShareId::from_random)
        .ok_or_else(unavailable)
}
