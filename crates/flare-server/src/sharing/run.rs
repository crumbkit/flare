//! The generic implementation of [`Api`] over flare-core's stores.

pub(super) use super::convert::shared;
use super::convert::{share_error, standing, summary};
use super::upload::{Timing, Upload, Uploaded};
use super::{
    Answer, Api, AskRefusal, Asking, Boxed, Call, Document, Owned, OwnedRefusal, ReadRefusal,
    Reading, Refusal, Sharing, TokenCheck, Versions,
};
use crumbkit_clock::{Clock, SystemClock};
use flare_auth_oidc::AdmitRefusal;
use flare_contract::{ApiCode, ExchangeRequest};
use flare_core::{
    AccessRequests, CommentStore, Creators, CursorStore, Deleted, Digest, FileStore, GrantStore,
    Marked, Principal, RecipientStore, Recipients, ResponseStore, SeenStore, ShareError, ShareId,
    ShareStore, ShareVersion, StoredFile, Teams, Timestamp, TokenId, TokenStore, TokenStoreError,
};
use secrecy::SecretString;
use serde::Serialize;

/// A JSON answer with `status`.
pub(super) fn json(status: u16, body: &impl Serialize) -> Answer {
    serde_json::to_string(body)
        .map(|text| (status, Some(text)))
        .map_err(|_| ApiCode::SharesUnavailable.into())
}

/// The token store's failure as a code.
pub(super) fn token_error(error: TokenStoreError) -> ApiCode {
    match error {
        TokenStoreError::CodeRefused => ApiCode::CodeRefused,
        TokenStoreError::NotFound => ApiCode::TokenNotFound,
        TokenStoreError::SessionEnded => ApiCode::SignInNeeded,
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

    async fn revoke(&self, who: &Principal, id: &TokenId, now: Timestamp) -> Answer {
        let owner = self.caller(who)?;
        self.tokens
            .revoke(id, owner, now)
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
    fn admits(&self, who: &Principal) -> Result<(), AdmitRefusal> {
        let person = who.person().ok_or(AdmitRefusal::NotListed)?;
        self.admit.admits(person, who.email(), who.admit_domain())
    }

    fn authenticate<'a>(
        &'a self,
        token: &'a SecretString,
        now: Timestamp,
    ) -> Boxed<'a, TokenCheck> {
        Box::pin(self.checked(token, now))
    }

    fn revoke_own<'a>(
        &'a self,
        token: &'a SecretString,
        id: &'a TokenId,
        now: Timestamp,
    ) -> Boxed<'a, Option<Answer>> {
        Box::pin(self.revoked_own(token, id, now))
    }

    fn issue_code<'a>(
        &'a self,
        who: &'a Principal,
        port: u16,
        session: Option<Digest>,
        now: Timestamp,
    ) -> Boxed<'a, Result<SecretString, ApiCode>> {
        Box::pin(self.code(who, port, session, now))
    }

    fn exchange(&self, request: ExchangeRequest, now: Timestamp) -> Boxed<'_, Answer> {
        Box::pin(self.exchanged(request, now))
    }

    fn run<'a>(&'a self, who: &'a Principal, call: Call, now: Timestamp) -> Boxed<'a, Answer> {
        Box::pin(async move {
            match call {
                Call::Create(request) => {
                    let timing = Timing::starting(now, &SystemClock);
                    self.create(who, request, &timing).await
                }
                Call::List {
                    scope,
                    after,
                    limit,
                    everyone,
                } => self.list(who, scope, after.as_ref(), limit, everyone).await,
                Call::Open(id, number) => self.open(who, &id, number).await,
                Call::Publish(id, request) => {
                    let timing = Timing::starting(now, &SystemClock);
                    self.publish(who, &id, request, &timing).await
                }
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
                    self.activity(who, &flares, (since, since_last.as_ref()), limit)
                        .await
                }
                Call::Responses {
                    flare,
                    before,
                    limit,
                } => self.responses(who, &flare, before.as_ref(), limit).await,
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
        id: &'a ShareId,
        version: Option<ShareVersion>,
    ) -> Boxed<'a, Result<Document, ReadRefusal>> {
        Box::pin(async move {
            Sharing::document(self, who, id, version)
                .await
                .map_err(|error| match error {
                    ShareError::Unavailable => ReadRefusal::Unavailable,
                    _ => ReadRefusal::NotFound,
                })
        })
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

    fn begin_delete<'a>(
        &'a self,
        who: &'a Principal,
        id: &'a ShareId,
        now: Timestamp,
    ) -> Boxed<'a, Result<Marked, Refusal>> {
        Box::pin(Sharing::begin_delete(self, who, id, now))
    }

    fn finish_delete<'a>(&'a self, mark: &'a Marked) -> Boxed<'a, Result<Deleted, ShareError>> {
        Box::pin(self.finish(mark))
    }

    fn html<'a>(
        &'a self,
        who: &'a Principal,
        id: &'a ShareId,
        version: ShareVersion,
    ) -> Boxed<'a, Result<StoredFile, ReadRefusal>> {
        Box::pin(self.html_file(who, id, version))
    }
}
