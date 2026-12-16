//! The generic implementation of [`Api`] over flare-core's stores.

pub(super) use super::convert::shared;
use super::convert::{flare_error, share_error, standing, summary};
use super::tokens::random_id;
use super::upload::{Upload, Uploaded};
use super::{
    Answer, Api, AskRefusal, Asking, Boxed, Call, Opening, Owned, OwnedRefusal, ReadRefusal,
    Reading, Refusal, Sharing, TokenCheck, Versions, check_share, check_version,
};
use crate::clock::Clock;
use flare_contract::{ApiCode, ExchangeRequest, ShareRequest, VersionRequest};
use flare_core::{
    AccessRequests, CommentStore, Creators, CursorStore, FileStore, FlareError, GrantStore,
    NewFlare, Principal, RecipientStore, Recipients, ResponseStore, SeenStore, ShareContent,
    ShareError, ShareId, ShareStore, ShareVersion, StoredFile, Teams, Timestamp, TokenId,
    TokenStore, TokenStoreError,
};
use secrecy::SecretString;
use serde::Serialize;

/// How many times a create draws a new id after `IdTaken`.
const DRAWS: usize = 3;

/// A JSON answer with `status`.
pub(super) fn json(status: u16, body: &impl Serialize) -> Answer {
    serde_json::to_string(body)
        .map(|text| (status, Some(text)))
        .map_err(|_| ApiCode::SharesUnavailable.into())
}

/// The share id that `text` names; a malformed id is a missing share.
pub(super) fn share_id(text: &str) -> Result<ShareId, Refusal> {
    ShareId::try_from(text).map_err(|_| ApiCode::ShareNotFound.into())
}

/// The token store's failure as a code.
pub(super) fn token_error(error: TokenStoreError) -> ApiCode {
    match error {
        TokenStoreError::CodeRefused => ApiCode::CodeRefused,
        TokenStoreError::NotFound => ApiCode::TokenNotFound,
        _ => ApiCode::TokensUnavailable,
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
{
    async fn create(&self, who: &Principal, request: ShareRequest, now: Timestamp) -> Answer {
        let (title, text) = check_share(&request)?;
        let (with, groups) = self.named(&request.with, false).await?;
        let re = request
            .re
            .iter()
            .map(|text| share_id(text))
            .collect::<Result<Vec<_>, _>>()?;
        for _ in 0..DRAWS {
            let id = ShareId::from_random(random_id().ok_or(ApiCode::SharesUnavailable)?);
            let flare = NewFlare::new(
                id,
                title.clone(),
                ShareContent::Document(text.clone()),
                with.clone(),
                re.clone(),
            )
            .with_groups(groups.clone());
            match self.flares.share(who, flare, now).await {
                Ok(flared) => return super::recipients::created(&flared),
                Err(FlareError::Share(ShareError::IdTaken)) => {}
                Err(error) => return Err(flare_error(error)),
            }
        }
        Err(ApiCode::SharesUnavailable.into())
    }

    /// Publishes the next version of a share for its owner. The answer is
    /// the share as the owner sees it, with the number that was written.
    async fn publish(
        &self,
        who: &Principal,
        id: &str,
        request: VersionRequest,
        now: Timestamp,
    ) -> Answer {
        let id = share_id(id)?;
        let text = check_version(&request)?;
        // This does less than an idempotent publish would: it takes no key,
        // so a client that repeats a post whose answer was lost writes a
        // second version with the same content. The owner finds the number
        // with `flare shares`. A key would need a column in every store.
        let number = self
            .flares
            .shares()
            .publish(who, &id, ShareContent::Document(text), now)
            .await
            .map_err(share_error)?;
        self.published(who, &id, number).await
    }

    /// The answer to a publish that wrote version `number`: the share as
    /// the owner sees it, with that number.
    pub(super) async fn published(
        &self,
        who: &Principal,
        id: &ShareId,
        number: ShareVersion,
    ) -> Answer {
        let opened = self
            .flares
            .shares()
            .open(who, id, Some(number))
            .await
            .map_err(share_error)?;
        let mut share = summary(&opened.share, standing(opened.standing));
        share.version = number.get();
        json(201, &share)
    }

    async fn revoke(&self, who: &Principal, id: &str, now: Timestamp) -> Answer {
        let id = TokenId::try_from(id).map_err(|_| ApiCode::TokenNotFound)?;
        let owner = self.caller(who)?;
        self.tokens
            .revoke(&id, owner, now)
            .await
            .map_err(token_error)?;
        Ok((204, None))
    }
}

impl<S, G, R, C, U, T, X, M, K, F, E, P, A> Api for Sharing<S, G, R, C, U, T, X, M, K, F, E, P, A>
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
    E: SeenStore,
    A: AccessRequests,
{
    fn admits(&self, who: &Principal) -> bool {
        self.admitted(who)
    }

    fn authenticate<'a>(
        &'a self,
        token: &'a SecretString,
        now: Timestamp,
    ) -> Boxed<'a, TokenCheck> {
        Box::pin(self.checked(token, now))
    }

    fn issue_code<'a>(
        &'a self,
        who: &'a Principal,
        port: u16,
        now: Timestamp,
    ) -> Boxed<'a, Result<SecretString, ApiCode>> {
        Box::pin(self.code(who, port, now))
    }

    fn exchange(&self, request: ExchangeRequest, now: Timestamp) -> Boxed<'_, Answer> {
        Box::pin(self.exchanged(request, now))
    }

    fn run<'a>(&'a self, who: &'a Principal, call: Call, now: Timestamp) -> Boxed<'a, Answer> {
        Box::pin(async move {
            match call {
                Call::Create(request) => self.create(who, request, now).await,
                Call::List {
                    scope,
                    after,
                    limit,
                    everyone,
                } => self.list(who, scope, after.as_ref(), limit, everyone).await,
                Call::Open(id, number) => self.open(who, &id, number).await,
                Call::Publish(id, request) => self.publish(who, &id, request, now).await,
                Call::Grant(id, request) => self.grant(who, &id, request, now).await,
                Call::ListGrants(id) => self.list_grants(who, &id).await,
                Call::RevokeGrants(id, request) => self.revoke_grants(who, &id, request).await,
                Call::CreateTeam(request) => self.create_team(who, &request, now).await,
                Call::ListTeams => self.list_teams(who).await,
                Call::ShowTeam(name) => self.show_team(who, &name).await,
                Call::DeleteTeam(name) => self.delete_team(who, &name).await,
                Call::TransferTeam(name, request) => self.transfer_team(who, &name, &request).await,
                Call::AddMembers(name, request) => {
                    self.change_members(who, &name, &request, true).await
                }
                Call::RemoveMembers(name, request) => {
                    self.change_members(who, &name, &request, false).await
                }
                Call::Activity {
                    flares,
                    since,
                    since_last,
                    limit,
                } => {
                    self.activity(
                        who,
                        &flares,
                        (since.as_deref(), since_last.as_deref()),
                        limit,
                    )
                    .await
                }
                Call::Responses {
                    flare,
                    before,
                    limit,
                } => self.responses(who, &flare, before.as_deref(), limit).await,
                Call::Comments(flare) => self.thread(who, &flare).await,
                Call::Post(request) => self.post(who, request, now).await,
                Call::Edit(id, request) => self.edit(who, &id, request, now).await,
                Call::Delete(id) => self.delete(who, &id, now).await,
                Call::Cursor(name) => self.cursor(who, &name).await,
                Call::SaveCursor(name, request) => self.save_cursor(who, &name, request).await,
                Call::Revoke(id) => self.revoke(who, &id, now).await,
                Call::Search {
                    text,
                    limit,
                    everyone,
                } => self.search(who, &text, limit, everyone).await,
                Call::SearchFields => super::search::fields(),
                Call::Inbox => self.inbox(who).await,
                Call::AccessRequests => self.access_requests(who, now).await,
                Call::Seen(id, marker) => self.mark_seen(who, &id, &marker, now).await,
                Call::Recipients { like, limit } => self.past_recipients(who, &like, limit).await,
                Call::Forget(person) => self.forget_recipient(who, &person).await,
            }
        })
    }

    fn read<'a>(
        &'a self,
        who: &'a Principal,
        id: &'a str,
        version: Option<&'a str>,
        now: Timestamp,
    ) -> Boxed<'a, Result<Reading, ReadRefusal>> {
        Box::pin(self.reading(who, id, version, now))
    }

    fn document<'a>(
        &'a self,
        who: &'a Principal,
        id: &'a str,
        version: Option<ShareVersion>,
    ) -> Boxed<'a, Result<Opening, Refusal>> {
        Box::pin(self.opening(who, id, version))
    }

    fn ask<'a>(
        &'a self,
        who: &'a Principal,
        id: &'a str,
        now: Timestamp,
    ) -> Boxed<'a, Result<Asking, AskRefusal>> {
        Box::pin(self.ask_owner(who, id, now))
    }

    fn versions<'a>(
        &'a self,
        who: &'a Principal,
        id: &'a str,
        older: u32,
        newer: u32,
    ) -> Boxed<'a, Result<Versions, ReadRefusal>> {
        Box::pin(self.versions(who, id, older, newer))
    }

    fn owned<'a>(
        &'a self,
        who: &'a Principal,
        after: Option<&'a str>,
    ) -> Boxed<'a, Result<Owned, OwnedRefusal>> {
        Box::pin(self.owned_page(who, after))
    }

    fn upload<'a>(
        &'a self,
        who: &'a Principal,
        upload: Upload,
        now: Timestamp,
        clock: &'a dyn Clock,
    ) -> Boxed<'a, Uploaded> {
        Box::pin(self.uploaded(who, upload, now, clock))
    }

    fn file<'a>(
        &'a self,
        who: &'a Principal,
        id: &'a str,
        version: &'a str,
        file: &'a str,
    ) -> Boxed<'a, Result<StoredFile, ReadRefusal>> {
        Box::pin(self.image_file(who, id, version, file))
    }

    fn html<'a>(
        &'a self,
        who: &'a Principal,
        id: &'a str,
        version: u32,
    ) -> Boxed<'a, Result<StoredFile, ReadRefusal>> {
        Box::pin(self.html_file(who, id, version))
    }
}
