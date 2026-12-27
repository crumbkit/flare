//! What one request carries into its handler: the shared app state, the
//! request's headers and URI, and the answers every handler
//! asks of them, such as the page's look, the path to return to and the
//! sign-in problem.

use crate::app::Shared;
use crate::app::slot::Slot;
use crate::appearance::Look;
use crate::auth::Admitted;
use crate::checks;
use crate::problem::{Code, Help, Problem};
use crate::sharing::log_domain_refusal;
use crate::sign_in::{HostedRefusal, HostedSignIn, Unsigned};
use crate::site::HOME;
use flare_auth_oidc::Clock as OidcClock;
use flare_core::Credential;
use http::{HeaderMap, Uri};

/// Whether the share API's admit rule takes a person the sign-in accepts.
pub(crate) enum Admission {
    /// The rule admits them.
    Admitted(Admitted),
    /// The sign-in accepts them, and the rule does not admit them.
    NotAdmitted(Admitted),
}

/// What one request carries into its handler.
pub(crate) struct Ctx<'a, K: OidcClock, H: HostedSignIn<K>> {
    pub(crate) shared: &'a Shared<K, H>,
    /// The request's in-work slot, which a handler that only waits lets go.
    pub(crate) slot: &'a Slot<'a>,
    pub(crate) headers: &'a HeaderMap,
    pub(crate) uri: &'a Uri,
}

impl<'a, K: OidcClock, H: HostedSignIn<K>> Ctx<'a, K, H> {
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

impl<K, H> Ctx<'_, K, H>
where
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

    /// The 401 problem, with the sign-in link: the hosted sign-in's
    /// address behind a proxy, or the OpenID Connect start link, which
    /// returns to this request's path.
    pub(crate) fn sign_in_needed(&self) -> Problem {
        let site = &self.shared.site;
        if let Unsigned::SignInAt(at) = site.hosted_sign_in().unsigned() {
            let help = Help::ProxySignIn(at.map(str::to_owned));
            return Problem::with_help(Code::SignInNeeded, help);
        }
        let back = if self.uri.path().starts_with('/') {
            self.uri.path()
        } else {
            HOME
        };
        let encoded: String = form_urlencoded::byte_serialize(back.as_bytes()).collect();
        let origin = site.origin().as_str();
        let start = format!("{origin}/auth/oidc/start?return_to={encoded}");
        Problem::with_help(Code::SignInNeeded, Help::HostedSignIn(start))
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
                let out = self.shared.site.hosted_sign_in().sign_out();
                Problem::with_help(Code::NotAdmitted, Help::SignOut(out.map(str::to_owned)))
            }
            HostedRefusal::Unavailable => Code::AuthUnavailable.into(),
            HostedRefusal::SignInNeeded => self.sign_in_needed(),
        }
    }
}
