//! What one request carries into its handler: the shared app state, the
//! request's headers, URI and arrival time, and the answers every handler
//! asks of them, such as the page's look, the path to return to, the
//! site's decision on an access and the sign-in problem.

use crate::app::Shared;
use crate::app::slot::Slot;
use crate::appearance::Look;
use crate::auth::Admitted;
use crate::checks;
use crate::problem::{Code, Help, Problem};
use crate::schemas::Schemas;
use crate::sharing::log_domain_refusal;
use crate::sign_in::{HostedRefusal, HostedSignIn, Unsigned};
use crate::site::SiteKind;
use flare_auth_oidc::Clock as OidcClock;
use flare_core::{Access, AuthError, Credential, Decision, PageStore, RecordStore, Resource};
use http::{HeaderMap, Uri};
use std::time::Instant;

/// Whether the share API's admit rule takes a person the sign-in accepts.
pub(crate) enum Admission {
    /// The rule admits them.
    Admitted(Admitted),
    /// The sign-in accepts them, and the rule does not admit them.
    NotAdmitted(Admitted),
}

/// What one request carries into its handler.
pub(crate) struct Ctx<'a, P, R, S, K: OidcClock, H: HostedSignIn<K>> {
    pub(crate) shared: &'a Shared<P, R, S, K, H>,
    /// The request's in-work slot, which a handler that only waits lets go.
    pub(crate) slot: &'a Slot<'a>,
    pub(crate) headers: &'a HeaderMap,
    pub(crate) uri: &'a Uri,
    pub(crate) now: Instant,
}

impl<'a, P, R, S, K: OidcClock, H: HostedSignIn<K>> Ctx<'a, P, R, S, K, H> {
    /// What the page answering this request is drawn with.
    pub(crate) fn look(&self) -> Look<'a> {
        Look::new(&self.shared.brand, self.headers)
    }

    /// The request's path and query, which a page's appearance menu and
    /// retry link return to.
    pub(crate) fn back(&self) -> String {
        self.uri
            .path_and_query()
            .map_or_else(|| self.uri.path().to_owned(), ToString::to_string)
    }
}

impl<P, R, S, K, H> Ctx<'_, P, R, S, K, H>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    /// The one value of `name` in the query, decoded.
    pub(crate) fn query(&self, name: &str) -> Option<String> {
        checks::query_value(self.uri, name)
    }

    /// Who `credential` names: the person the site's sign-in accepts, when
    /// the share API's admit rule admits them too. A live session or a
    /// sign-in's bearer token reaches a handler only through this, so each
    /// request checks the rule. Flare's own tokens are checked in
    /// `sharing/token_calls.rs`, and a view token's person in
    /// `sharing/files.rs`. The admit rule names people, so a site with a
    /// share API refuses a principal with no person. A site with no share
    /// API has only its sign-in's rule.
    pub(crate) async fn signed_in(
        &self,
        credential: &Credential,
    ) -> Result<Admitted, HostedRefusal> {
        match self.admission(credential).await? {
            Admission::Admitted(admitted) => Ok(admitted),
            Admission::NotAdmitted(_) => Err(HostedRefusal::NotAdmitted),
        }
    }

    /// [`Ctx::signed_in`], which keeps the person whom the sign-in accepts
    /// and the admit rule refuses, so a page can name the account it
    /// refuses. A caller that gets [`Admission::NotAdmitted`] must refuse.
    ///
    /// A credential that a `domain` rule refuses because another rule
    /// admitted it answers as an expired one,
    /// [`HostedRefusal::SignInNeeded`], so the person signs in again under
    /// the current rule.
    pub(crate) async fn admission(
        &self,
        credential: &Credential,
    ) -> Result<Admission, HostedRefusal> {
        let admitted = self.shared.site.sign_in(credential).await?;
        let Some(api) = self.shared.sharing.as_deref() else {
            return Ok(Admission::Admitted(admitted));
        };
        let Err(refusal) = api.admits(&admitted.principal) else {
            return Ok(Admission::Admitted(admitted));
        };
        if refusal.domain_cause().is_none() {
            return Ok(Admission::NotAdmitted(admitted));
        }
        let kind = match credential {
            Credential::Session(_) => "session",
            _ => "token",
        };
        log_domain_refusal(kind, refusal);
        Err(HostedRefusal::SignInNeeded)
    }

    /// Asks the side that admitted the request whether it may do `access`
    /// to `resource`.
    pub(crate) async fn allow(
        &self,
        admitted: &Admitted,
        access: Access,
        resource: &Resource,
    ) -> Result<(), Problem> {
        match self.shared.site.authorize(admitted, access, resource).await {
            Ok(Decision::Allowed) => Ok(()),
            Ok(_) => Err(Code::Denied.into()),
            Err(AuthError::Rejected) => Err(self.sign_in_needed()),
            Err(_) => Err(Code::AuthUnavailable.into()),
        }
    }

    /// The 401 problem, with the sign-in link when there is one: the
    /// OpenID Connect start link when it is on, or the hosted sign-in's
    /// address. The local site also says to run `flare open`.
    pub(crate) fn sign_in_needed(&self) -> Problem {
        let site = &self.shared.site;
        if let Some(Unsigned::SignInAt(at)) = site.hosted_sign_in().map(HostedSignIn::unsigned) {
            let help = Help::ProxySignIn(at.map(str::to_owned));
            return Problem::with_help(Code::SignInNeeded, help);
        }
        let start = self.shared.oidc_origin().map(|origin| {
            let back = if self.uri.path().starts_with('/') {
                self.uri.path()
            } else {
                site.kind().home()
            };
            let encoded: String = form_urlencoded::byte_serialize(back.as_bytes()).collect();
            format!("{origin}/auth/oidc/start?return_to={encoded}")
        });
        let help = match (site.kind(), start) {
            (SiteKind::Hosted, Some(start)) => Help::HostedSignIn(start),
            (_, start) => Help::SignIn(start),
        };
        Problem::with_help(Code::SignInNeeded, help)
    }

    /// The problem of a credential that the site's sign-in refused. A
    /// refused check is logged by name and answers with no sign-in link, so
    /// a misconfigured issuer or audience cannot loop the browser.
    pub(crate) fn refused(&self, refusal: HostedRefusal) -> Problem {
        match refusal {
            HostedRefusal::Refused { check } => {
                tracing::info!(check, "the sign-in refused a credential");
                Code::ProxyRefused.into()
            }
            HostedRefusal::NotAdmitted => {
                let out = self
                    .shared
                    .site
                    .hosted_sign_in()
                    .and_then(HostedSignIn::sign_out);
                Problem::with_help(Code::NotAdmitted, Help::SignOut(out.map(str::to_owned)))
            }
            HostedRefusal::Unavailable => Code::AuthUnavailable.into(),
            _ => self.sign_in_needed(),
        }
    }
}
