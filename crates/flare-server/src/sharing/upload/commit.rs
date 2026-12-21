//! The one create and the one publish of every share and version: a
//! share sent as JSON, with its images, or as an HTML file. Each caller
//! checks its body and the caller's right first, and builds the values
//! these steps take: the flare or the version's content, and the
//! [`Payload`] of files to put before the commit. The outcomes follow the
//! table in `upload.rs`.

use super::{DRAWS, Settle, Timing, new_share_id, settle_create, unavailable};
use crate::sharing::convert::{flare_error, share_error};
use crate::sharing::tokens::random_id;
use crate::sharing::upload::prepare::Prepared;
use crate::sharing::{Answer, CheckedHtml, Refusal, Sharing};
use flare_core::{
    CommentStore, Creators, CursorStore, FileBytes, FileId, FileStore, FileStoreError, FlareError,
    GrantStore, MediaType, NewFile, NewFlare, Principal, RecipientStore, Recipients, ResponseStore,
    ShareContent, ShareError, ShareId, ShareStore, Teams, TokenStore, VersionImage, VersionImages,
};
use hyper::body::Bytes;

/// The media type that an HTML share's file is stored under.
const HTML: &str = "text/html";

/// The files an upload puts before its commit.
pub(in crate::sharing) enum Payload {
    /// The images of a document, ready to store; none for a share sent as
    /// JSON.
    Images(Vec<Prepared>),
    /// The one file of an HTML share, stored as the file id.
    Html(FileId, CheckedHtml<Bytes>),
}

impl Payload {
    /// The files of a share or a version with no images.
    pub(in crate::sharing) fn none() -> Self {
        Self::Images(Vec::new())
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
    /// Creates the flare that `flare` builds for a share id, starting with
    /// `first`: puts the files of `payload` under the id, then writes the
    /// share. A taken id deletes the files and draws again, at most
    /// [`DRAWS`] times.
    pub(in crate::sharing) async fn create_share(
        &self,
        who: &Principal,
        flare: impl Fn(ShareId) -> NewFlare,
        payload: &Payload,
        first: ShareId,
        timing: &Timing<'_>,
        cleanup_failed: &mut bool,
    ) -> Answer {
        let mut id = first;
        for _ in 0..DRAWS {
            let mut sent = Vec::new();
            let table = match self.put_payload(&id, payload, &mut sent).await {
                Ok(table) if !timing.late() => table,
                Ok(_) => return self.refuse(&id, &sent, unavailable(), cleanup_failed).await,
                Err(refusal) => return self.refuse(&id, &sent, refusal, cleanup_failed).await,
            };
            let new = flare(id.clone()).with_images(table);
            match self.flares.share(who, new, timing.now).await {
                Ok(flared) => return crate::sharing::recipients::created(&flared),
                Err(FlareError::Share(ShareError::IdTaken)) => {
                    *cleanup_failed |= !self.clean_up(&id, &sent).await;
                }
                Err(error) => {
                    let keep = matches!(settle_create(&error), Settle::Keep);
                    let refusal = flare_error(error);
                    if keep {
                        return Err(refusal);
                    }
                    return self.refuse(&id, &sent, refusal, cleanup_failed).await;
                }
            }
            id = new_share_id()?;
        }
        Err(unavailable())
    }

    /// Publishes `content` as the next version of share `id`: puts the
    /// files of `payload` under the share, then writes the version.
    pub(in crate::sharing) async fn publish_share(
        &self,
        who: &Principal,
        id: &ShareId,
        content: ShareContent,
        payload: &Payload,
        timing: &Timing<'_>,
        cleanup_failed: &mut bool,
    ) -> Answer {
        let mut sent = Vec::new();
        let table = match self.put_payload(id, payload, &mut sent).await {
            Ok(table) if !timing.late() => table,
            Ok(_) => return self.refuse(id, &sent, unavailable(), cleanup_failed).await,
            Err(refusal) => return self.refuse(id, &sent, refusal, cleanup_failed).await,
        };
        let shares = self.flares.shares();
        match shares
            .publish_with_images(who, id, content, table, timing.now)
            .await
        {
            Ok(number) => self.published(who, id, number).await,
            Err(ShareError::Unavailable) => Err(share_error(ShareError::Unavailable).into()),
            Err(error) => {
                let refusal = share_error(error).into();
                self.refuse(id, &sent, refusal, cleanup_failed).await
            }
        }
    }

    /// Puts each file of `payload` under share `id`, recording each file
    /// id in `sent` before its put, and returns the image table that lists
    /// the images.
    async fn put_payload(
        &self,
        id: &ShareId,
        payload: &Payload,
        sent: &mut Vec<FileId>,
    ) -> Result<VersionImages, Refusal> {
        match payload {
            Payload::Images(images) => {
                let mut rows = Vec::with_capacity(images.len());
                for image in images {
                    let file = FileId::from_random(random_id().ok_or_else(unavailable)?);
                    let media = MediaType::try_from(image.format.media_type())
                        .map_err(|_| unavailable())?;
                    let bytes =
                        FileBytes::try_from(image.bytes.clone()).map_err(|_| unavailable())?;
                    let size = u32::try_from(image.bytes.len()).map_err(|_| unavailable())?;
                    let new = NewFile::new(id.clone(), file.clone(), media.clone(), bytes);
                    self.put_file(new, sent).await?;
                    rows.push(VersionImage::new(image.path.clone(), file, media, size));
                }
                VersionImages::try_from(rows).map_err(|_| unavailable())
            }
            Payload::Html(file, html) => {
                let media = MediaType::try_from(HTML).map_err(|_| unavailable())?;
                let bytes =
                    FileBytes::try_from(html.bytes().to_vec()).map_err(|_| unavailable())?;
                self.put_file(NewFile::new(id.clone(), file.clone(), media, bytes), sent)
                    .await?;
                Ok(VersionImages::default())
            }
        }
    }

    /// Puts `new`, recording its id in `sent` before the put.
    async fn put_file(&self, new: NewFile, sent: &mut Vec<FileId>) -> Result<(), Refusal> {
        sent.push(new.id().clone());
        match self.files.put(new).await {
            Ok(()) => Ok(()),
            Err(FileStoreError::IdTaken) => {
                // The id names another upload's file, which this one must
                // never delete.
                sent.pop();
                Err(unavailable())
            }
            Err(_) => Err(unavailable()),
        }
    }

    /// Deletes the files in `sent` and answers `refusal`.
    async fn refuse(
        &self,
        id: &ShareId,
        sent: &[FileId],
        refusal: Refusal,
        cleanup_failed: &mut bool,
    ) -> Answer {
        *cleanup_failed |= !self.clean_up(id, sent).await;
        Err(refusal)
    }

    /// Deletes each file in `sent` under share `id`, and whether every
    /// delete succeeded. A failure logs one warning that names the ids.
    async fn clean_up(&self, id: &ShareId, sent: &[FileId]) -> bool {
        let mut failed = Vec::new();
        for file in sent {
            if self.files.delete(id, file).await.is_err() {
                failed.push(file.as_str().to_owned());
            }
        }
        if failed.is_empty() {
            return true;
        }
        tracing::warn!(
            share = id.as_str(),
            files = ?failed,
            "files that no version lists could not be deleted; the sweep deletes them after 30 minutes"
        );
        false
    }
}
