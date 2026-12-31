//! [`Sharing`]: the share API's service, token store and recipients
//! directory, which [`App::with_sharing`](crate::App::with_sharing) adds to
//! a hosted site.
//!
//! The handlers reach it through [`Api`], a trait with boxed futures, so
//! the app keeps its four type parameters and no handler names a store
//! type. `run.rs` holds the generic implementation, `document.rs` the one
//! read of a version that the reading page and the document route share,
//! `read.rs` the reading page's read and its get flare address, `owned.rs`
//! the Shared by me page's read, `compare.rs` the compare page's read,
//! `convert.rs` turns flare-core's values and refusals into the
//! contract's, and `tokens.rs` mints and reads tokens and login codes.
//! `upload.rs` runs a share or a version sent with its images, and
//! `files.rs` holds the file store a site without one uses and the file
//! route's read.
//!
//! [`check_share`] and [`check_version`] are the checks that a create and a
//! new version apply to their body before any store call. The `flare share
//! --dry-run` command calls the same two functions, so a dry run refuses
//! what the server would refuse.
//!
//! A token's text is `flare_<id>_<secret>`: the id is 32 hexadecimal
//! characters and the secret 43 base64url characters of 32 random bytes.
//! The store keeps the SHA-256 of the secret. A login code is 43 base64url
//! characters of 32 random bytes, and the store keeps its SHA-256.

mod access;
mod activity;
mod call;
mod checks;
mod comments;
mod compare;
mod convert;
mod deletes;
mod document;
mod files;
mod grants;
mod inbox;
mod list;
mod open;
mod owned;
mod read;
mod recipients;
mod responses;
mod run;
mod search;
mod teams;
mod token_calls;
mod tokens;
mod upload;

pub use access::NoAccessRequests;
pub(crate) use access::{AskRefusal, Asking};
pub(crate) use call::{
    Call, activity_cursor, comment_id, cursor_name, response_cursor, share_id, team_name, token_id,
};
pub use checks::{
    BodyRefused, CheckedHtml, check_html, check_html_share, check_html_version, check_share,
    check_version,
};
pub(crate) use compare::Versions;
pub(crate) use document::{Document, Source};
pub use files::NoFiles;
pub use inbox::NoSeen;
pub(crate) use list::list_after;
pub(crate) use owned::{Owned, OwnedRefusal, OwnedRow};
pub(crate) use read::{Count, ReadRefusal, Reading};
pub use read::{GetFlare, NotGetFlare};
pub(crate) use responses::{FIRST_PAGE, ResponseCount};
pub(crate) use search::search_call;
pub(crate) use tokens::{LoginRedirect, LoginState, bearer_of};
pub(crate) use upload::{ImagePart, Upload, Uploaded};

use crumbkit_clock::Clock;
use flare_auth_oidc::{Admit, AdmitRefusal};
use flare_contract::{ApiCode, ExchangeRequest};
use flare_core::{
    Admission, AllAdmitted, Deleted, Digest, Flares, MailDomain, Marked, NoRecipients, NoTeams,
    Principal, ShareError, ShareId, ShareVersion, StoredFile, Timestamp, TokenId,
};
use secrecy::SecretString;
use std::fmt;
use std::future::Future;
use std::pin::Pin;

/// A boxed future that the [`Api`] trait returns.
pub(crate) type Boxed<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The share API's parts: the [`Flares`] service with its teams and its
/// creators rule, the token store, the directory that resolves `--with`
/// identifiers, the admit rule that decides who gets any page or API route
/// that needs a sign-in, the get flare address that [`Sharing::with_get_flare`] sets, the seen
/// store that [`Sharing::with_seen`] sets, and the access request store
/// that [`Sharing::with_access_requests`] sets, which also turns on the
/// no-access page. `P` keeps each granter's past recipients, which
/// [`Flares::with_recipients`] sets.
pub struct Sharing<
    S,
    G,
    R,
    C,
    U,
    T,
    X,
    M = NoTeams,
    K = AllAdmitted,
    F = NoFiles,
    E = NoSeen,
    P = NoRecipients,
    A = NoAccessRequests,
> {
    flares: Flares<S, G, R, C, U, M, K, P>,
    files: F,
    seen: E,
    access: A,
    ask_owner: bool,
    tokens: T,
    recipients: X,
    admit: Admit,
    get_flare: Option<GetFlare>,
    deletes: Option<deletes::Deletes>,
}

/// The share service's view of the site's admit rule, which an everyone
/// grant records as its audience. A rule this match does not know, which
/// `Admit` being non-exhaustive allows, maps to [`Admission::Anyone`], as
/// the rule that admits everyone signed in does, so an everyone grant
/// under it is refused unless the deployment turns on
/// `everyone_signed_in`.
fn admission(admit: &Admit) -> Admission {
    match admit {
        Admit::Anyone => Admission::Anyone,
        Admit::Domain(rule) => Admission::Domain(MailDomain::from(rule.domain())),
        Admit::Emails(_) => Admission::Listed,
        // A rule added to `Admit` after this match may admit anyone, so
        // its everyone grants meet the same refusal as `Admit::Anyone`'s
        // until the match names it. Listed would record the admitted
        // audience, which opens to everyone the new rule signs in.
        _ => Admission::Anyone,
    }
}

impl<S, G, R, C, U, T, X, M, K, P> Sharing<S, G, R, C, U, T, X, M, K, NoFiles, NoSeen, P> {
    /// The share API over `flares`, keeping tokens in `tokens` and
    /// resolving recipients with `recipients`. `admit` decides who gets any
    /// page or API route of the site that needs a sign-in, also when the
    /// site's sign-in has a wider rule of its own: the site asks it about
    /// the person of every session, sign-in token and flare token, and
    /// about the owner of a login code when the code is exchanged. The share
    /// service writes and reads everyone grants under `admit`. Its reading
    /// pages link to no get flare address.
    #[must_use]
    pub fn new(
        flares: Flares<S, G, R, C, U, M, K, P>,
        tokens: T,
        recipients: X,
        admit: Admit,
    ) -> Self {
        Self {
            flares: flares.admitting(admission(&admit), false),
            files: NoFiles,
            seen: NoSeen,
            access: NoAccessRequests,
            ask_owner: false,
            tokens,
            recipients,
            admit,
            get_flare: None,
            deletes: None,
        }
    }
}

impl<S, G, R, C, U, T, X, M, K, F, E, P, A> fmt::Debug
    for Sharing<S, G, R, C, U, T, X, M, K, F, E, P, A>
{
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Sharing").finish_non_exhaustive()
    }
}

/// Which shares a list shows: the caller's own, or those granted to the
/// caller. It is the contract's scope, which a share cursor also names.
pub(crate) use flare_contract::ListScope as Scope;

/// A refusal of the share API: its code, and what the document adds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refusal {
    pub(crate) code: ApiCode,
    pub(crate) detail: Option<String>,
    pub(crate) share: Option<String>,
    /// Each error of a search that did not run.
    pub(crate) errors: Vec<flare_contract::SearchError>,
    /// The members a team change wrote before a store refusal stopped it.
    pub(crate) changed: Vec<String>,
    /// The `with` identifier refused, exactly as the request sent it.
    /// A box keeps the refusal under clippy's size limit for an error.
    pub(crate) recipient: Option<Box<str>>,
}

impl From<BodyRefused> for Refusal {
    fn from(refused: BodyRefused) -> Self {
        Self {
            code: refused.code,
            detail: refused.detail,
            share: None,
            errors: Vec::new(),
            changed: Vec::new(),
            recipient: None,
        }
    }
}

impl From<ApiCode> for Refusal {
    fn from(code: ApiCode) -> Self {
        Self {
            code,
            detail: None,
            share: None,
            errors: Vec::new(),
            changed: Vec::new(),
            recipient: None,
        }
    }
}

/// An answer of the share API: a status and a JSON body, or none.
pub(crate) type Answer = Result<(u16, Option<String>), Refusal>;

/// What a bearer token proved.
#[derive(Debug)]
pub(crate) enum TokenCheck {
    /// An active flare token of this principal.
    Principal(Principal),
    /// The text is not a flare token, so the deployment's authenticator
    /// decides.
    NotOurs,
    /// A flare token that does not authenticate, whose owner the admit
    /// rule no longer admits, or a store failure.
    Refused(ApiCode),
}

/// The share API with its stores' types erased.
pub(crate) trait Api: Send + Sync {
    /// Checks a bearer token at `now`.
    fn authenticate<'a>(&'a self, token: &'a SecretString, now: Timestamp)
    -> Boxed<'a, TokenCheck>;

    /// Revokes the token `id` for a request whose bearer `token` is that
    /// same flare token, at `now`, without asking the admit rule. Answers
    /// `None` when `token` is not a flare token or names another id. A
    /// token that is unknown, has another secret, or is not active
    /// answers `sign_in_needed`.
    fn revoke_own<'a>(
        &'a self,
        token: &'a SecretString,
        id: &'a TokenId,
        now: Timestamp,
    ) -> Boxed<'a, Option<Answer>>;

    /// Whether the site's admit rule still admits `who`, which a session
    /// cookie must pass as a bearer token does, or why it does not. A
    /// principal with no person is refused as not listed.
    fn admits(&self, who: &Principal) -> Result<(), AdmitRefusal>;

    /// Issues a login code for the person `who` signed in as, and the CLI
    /// on `port`. When `session` names the browser session that asks, the
    /// code is issued only while that session exists.
    fn issue_code<'a>(
        &'a self,
        who: &'a Principal,
        port: u16,
        session: Option<Digest>,
        now: Timestamp,
    ) -> Boxed<'a, Result<SecretString, ApiCode>>;

    /// Exchanges a login code for a token.
    fn exchange(&self, request: ExchangeRequest, now: Timestamp) -> Boxed<'_, Answer>;

    /// Runs one request of an authenticated caller.
    fn run<'a>(&'a self, who: &'a Principal, call: Call, now: Timestamp) -> Boxed<'a, Answer>;

    /// Opens share `id` for the reading page: version `version` when the
    /// query names one, and the latest otherwise.
    fn read<'a>(
        &'a self,
        who: &'a Principal,
        id: &'a str,
        version: Option<&'a str>,
        now: Timestamp,
    ) -> Boxed<'a, Result<Reading, ReadRefusal>>;

    /// Opens version `version` of share `id`, or its latest, for the
    /// document route, through the read that the reading page makes. Every
    /// refusal but a store failure is `NotFound`, whatever the site shows on
    /// its reading page.
    fn document<'a>(
        &'a self,
        who: &'a Principal,
        id: &'a ShareId,
        version: Option<ShareVersion>,
    ) -> Boxed<'a, Result<Document, ReadRefusal>>;

    /// Asks the owner of share `id` for access for `who` at `now`, from
    /// the no-access page's button.
    fn ask<'a>(
        &'a self,
        who: &'a Principal,
        id: &'a str,
        now: Timestamp,
    ) -> Boxed<'a, Result<Asking, AskRefusal>>;

    /// Opens versions `older` and `newer` of share `id` for the compare
    /// page, each through `Shares::open`.
    fn versions<'a>(
        &'a self,
        who: &'a Principal,
        id: &'a str,
        older: u32,
        newer: u32,
    ) -> Boxed<'a, Result<Versions, ReadRefusal>>;

    /// One page of the flares `who` owns for the Shared by me page, after
    /// the share cursor `after` when the page's link names one.
    fn owned<'a>(
        &'a self,
        who: &'a Principal,
        after: Option<&'a str>,
    ) -> Boxed<'a, Result<Owned, OwnedRefusal>>;

    /// Runs one upload, a share or a version sent with its images, of an
    /// authenticated caller. The upload refuses to commit once 5 minutes
    /// have passed on `clock` since it started.
    fn upload<'a>(
        &'a self,
        who: &'a Principal,
        upload: Upload,
        now: Timestamp,
        clock: &'a dyn Clock,
    ) -> Boxed<'a, Uploaded>;

    /// File `file` of version `version` of share `id`, when the caller may
    /// open that version and its image table lists the file.
    fn file<'a>(
        &'a self,
        who: &'a Principal,
        id: &'a str,
        version: &'a str,
        file: &'a str,
    ) -> Boxed<'a, Result<StoredFile, ReadRefusal>>;

    /// Checks that `who` owns share `id` and marks it as being deleted at
    /// `now`; every other caller gets the not found a missing share gets.
    fn begin_delete<'a>(
        &'a self,
        who: &'a Principal,
        id: &'a ShareId,
        now: Timestamp,
    ) -> Boxed<'a, Result<Marked, Refusal>>;

    /// Runs every step of the delete that `mark` began.
    fn finish_delete<'a>(&'a self, mark: &'a Marked) -> Boxed<'a, Result<Deleted, ShareError>>;

    /// The HTML file of version `version` of share `id`, for a viewer whom
    /// the site's admit rule still admits and who may open that version.
    /// The content host reads it for a view token.
    fn html<'a>(
        &'a self,
        who: &'a Principal,
        id: &'a ShareId,
        version: ShareVersion,
    ) -> Boxed<'a, Result<StoredFile, ReadRefusal>>;
}

/// Writes the operator's log line for a credential that the `domain` rule
/// refused because another rule admitted it, when `refusal` is such a
/// refusal. `credential` is `session`, `code` or `token`. The line holds no
/// address, domain or token id.
pub(crate) fn log_domain_refusal(credential: &'static str, refusal: AdmitRefusal) {
    if let Some(cause) = refusal.domain_cause() {
        tracing::info!(
            credential,
            cause,
            "the admit rule refused a credential that has no matching admitted domain"
        );
    }
}

#[cfg(test)]
mod tests;
