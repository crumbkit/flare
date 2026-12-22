//! [`Problem`]: every refusal and failure of the server, with its status
//! and code. On a page's path, a client that asks for JSON gets an RFC 9457
//! problem document, and a browser gets a small flare document with the
//! same code. On a path under `/api/` every client gets a problem document
//! whose code is an `ApiCode`, which [`Code::on_api`] gives.

use crate::appearance::Look;
use crate::brand::Branding;
use crate::docs::{self, Band, Doc};
use crate::reply::Reply;
use http::StatusCode;
use http::header::{ACCEPT, HeaderMap};

mod on_api;
#[cfg(test)]
mod tests;

pub(crate) use on_api::document_reply;

/// The refusals and failures, one per code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Code {
    NotFound,
    MethodNotAllowed,
    BadQuery,
    ListLinkStale,
    Host,
    Origin,
    CrossSite,
    Framed,
    NotFramed,
    HeadersTooLarge,
    BodyTooLarge,
    UploadTooLarge,
    Slow,
    BadBody,
    SignInNeeded,
    BadCredential,
    ProxyRefused,
    NotAdmitted,
    AuthUnavailable,
    FormsUnavailable,
    BadPost,
    ShareNotFound,
    SharesUnavailable,
    UsageAdminsOnly,
    UsageUnavailable,
    UsageDeadline,
    UsageTooManyItems,
    CannotRender,
    OidcRefused,
    OidcUnavailable,
    BadReturn,
    ServerBusy,
    NotReady,
    Deadline,
    Fault,
}

impl Code {
    /// The status, the code text and the one-line title.
    pub(crate) fn facts(self) -> (StatusCode, &'static str, &'static str) {
        let (status, text) = self.status_and_text();
        (status, text, self.title())
    }

    /// The status and the code text.
    fn status_and_text(self) -> (StatusCode, &'static str) {
        use StatusCode as S;
        match self {
            Self::NotFound => (S::NOT_FOUND, "request::not_found"),
            Self::MethodNotAllowed => (S::METHOD_NOT_ALLOWED, "request::method_not_allowed"),
            Self::BadQuery | Self::ListLinkStale => (S::BAD_REQUEST, "request::bad_query"),
            Self::Host => (S::FORBIDDEN, "request::host"),
            Self::Origin => (S::FORBIDDEN, "request::origin"),
            Self::CrossSite => (S::FORBIDDEN, "request::cross_site"),
            Self::Framed => (S::FORBIDDEN, "request::framed"),
            Self::NotFramed => (S::FORBIDDEN, "content::not_framed"),
            Self::HeadersTooLarge => (
                S::REQUEST_HEADER_FIELDS_TOO_LARGE,
                "request::headers_too_large",
            ),
            Self::BodyTooLarge | Self::UploadTooLarge => {
                (S::PAYLOAD_TOO_LARGE, "request::body_too_large")
            }
            Self::Slow => (S::REQUEST_TIMEOUT, "request::slow"),
            Self::BadBody => (S::BAD_REQUEST, "request::bad_body"),
            Self::SignInNeeded => (S::UNAUTHORIZED, "auth::sign_in_needed"),
            Self::BadCredential => (S::UNAUTHORIZED, "auth::bad_credential"),
            Self::ProxyRefused => (S::UNAUTHORIZED, "auth::proxy_refused"),
            Self::NotAdmitted => (S::FORBIDDEN, "auth::not_admitted"),
            Self::AuthUnavailable => (S::SERVICE_UNAVAILABLE, "auth::unavailable"),
            Self::FormsUnavailable => (S::SERVICE_UNAVAILABLE, "forms::unavailable"),
            Self::BadPost => (S::BAD_REQUEST, "forms::bad_post"),
            Self::ShareNotFound => (S::NOT_FOUND, "shares::not_found"),
            Self::SharesUnavailable => (S::SERVICE_UNAVAILABLE, "shares::unavailable"),
            Self::UsageAdminsOnly => (S::FORBIDDEN, "usage::admins_only"),
            Self::UsageUnavailable | Self::UsageDeadline | Self::UsageTooManyItems => {
                (S::SERVICE_UNAVAILABLE, "usage::unavailable")
            }
            Self::CannotRender => (S::INTERNAL_SERVER_ERROR, "pages::cannot_render"),
            Self::OidcRefused => (S::FORBIDDEN, "oidc::refused"),
            Self::OidcUnavailable => (S::SERVICE_UNAVAILABLE, "oidc::unavailable"),
            Self::BadReturn => (S::BAD_REQUEST, "oidc::bad_return"),
            Self::ServerBusy => (S::SERVICE_UNAVAILABLE, "server::busy"),
            Self::NotReady => (S::SERVICE_UNAVAILABLE, "server::not_ready"),
            Self::Deadline => (S::SERVICE_UNAVAILABLE, "server::deadline"),
            Self::Fault => (S::INTERNAL_SERVER_ERROR, "server::fault"),
        }
    }

    /// The one-line title that a person reads.
    fn title(self) -> &'static str {
        match self {
            Self::NotFound => "Nothing is here.",
            Self::MethodNotAllowed => "This path does not take that method.",
            Self::BadQuery => "The request's query is missing a value or holds a malformed one.",
            Self::ListLinkStale => "This list link is out of date",
            Self::Host => "The request's Host header is not this server's.",
            Self::Origin => {
                "A request that changes something must come from this server's own pages."
            }
            Self::CrossSite => "Another site's page asked for this with your sign-in.",
            Self::NotFramed => "This address opens only inside the frame of a reading page.",
            Self::Framed => "A frame asked for this with your sign-in. Open it in its own tab.",
            Self::HeadersTooLarge => "The request's headers are larger than 32 KiB.",
            Self::BodyTooLarge => "The request's body is larger than 1 MiB.",
            Self::UploadTooLarge => {
                "The request's body, a document with its images, is larger than 4 MiB."
            }
            Self::Slow => "The request's body did not arrive in time.",
            Self::BadBody => "The request's body could not be read.",
            Self::SignInNeeded => "Sign in to see this.",
            Self::BadCredential => "The request's credential is malformed or repeated.",
            Self::ProxyRefused => {
                "The sign-in in front of this site sent a token that this site refused. The operator's log names the check."
            }
            Self::NotAdmitted => "You are signed in, and this site does not admit your account.",
            Self::AuthUnavailable => "The server cannot check your sign-in now.",
            Self::FormsUnavailable => {
                "The server cannot check form tokens until flare serve is started again."
            }
            Self::BadPost => "The post is not one this server's forms send.",
            Self::ShareNotFound => {
                "No share here is open to you. Ask its owner to share it with your address."
            }
            Self::SharesUnavailable => "The share store did not answer. Try again.",
            Self::UsageAdminsOnly => "Only this site's admins can see the usage page.",
            Self::UsageUnavailable => {
                "The usage counts could not be read, because a store did not answer. Try again later."
            }
            Self::UsageDeadline => {
                "The usage counts could not be read, because counting took longer than 20 seconds. Try again later."
            }
            Self::UsageTooManyItems => {
                "The usage counts could not be read, because the stores hold more than 500,000 items, the most one count reads. Try again later."
            }
            Self::CannotRender => "The page could not be rendered.",
            Self::OidcRefused => "The sign-in was refused. Start it again from flare.",
            Self::OidcUnavailable => "The sign-in provider is unavailable. Try again.",
            Self::BadReturn => "The sign-in must return to a path on this server.",
            Self::ServerBusy => "The server is busy. Try again.",
            Self::NotReady => {
                "A store that the server needs does not answer. The operator's log names it."
            }
            Self::Deadline => {
                "The request took longer than 30 seconds, and the server stopped it. Reload to see whether a save landed."
            }
            Self::Fault => "The server failed while answering. The failure is logged.",
        }
    }

    /// The code text, such as `request::not_found`.
    pub(crate) fn text(self) -> &'static str {
        self.status_and_text().1
    }
}

/// What a refusal document offers beside its message.
#[derive(Debug, Clone, Default)]
pub(crate) enum Help {
    /// Nothing more.
    #[default]
    Nothing,
    /// How to sign in with OpenID Connect: a link to this start URL.
    HostedSignIn(String),
    /// How to sign in behind a single sign-on proxy: a link to its sign-in
    /// address, when configured.
    ProxySignIn(Option<String>),
    /// How to sign in as another account: a link to the sign-out address,
    /// when configured.
    SignOut(Option<String>),
    /// The refusal of `/cli/login` to a person the admit rule does not
    /// admit: a line that names their `account` and says how to stop the
    /// `flare` command, then the sign-out link, when configured.
    CliNotAdmitted {
        /// The account the sign-in accepted.
        account: String,
        /// The sign-out address.
        sign_out: Option<String>,
    },
    /// A link that asks for this local path again.
    Retry(String),
    /// A link to the first page of Shared by me.
    SharedByMe,
}

/// A refusal or failure, ready to answer.
#[derive(Debug, Clone)]
pub(crate) struct Problem {
    code: Code,
    help: Help,
}

impl From<Code> for Problem {
    fn from(code: Code) -> Self {
        Self {
            code,
            help: Help::Nothing,
        }
    }
}

impl Problem {
    /// The problem `code` with `help` in its document.
    pub(crate) fn with_help(code: Code, help: Help) -> Self {
        Self { code, help }
    }

    /// The reply on a path outside `/api/`: a problem document when the request's
    /// `Accept` names JSON, and a flare document drawn with the
    /// deployment's `brand` otherwise.
    pub(crate) fn reply(&self, headers: &HeaderMap, brand: &Branding) -> Reply {
        let (status, code, title) = self.code.facts();
        if wants_json(headers) {
            let document = serde_json::json!({
                "type": "about:blank",
                "title": title,
                "status": status.as_u16(),
                "code": code,
            });
            return Reply::with_body(status, PROBLEM, document.to_string());
        }
        let mut main = format!("<div class=\"msg bad\"><b>{}</b>", docs::escape(title));
        match &self.help {
            Help::Nothing => {}
            Help::HostedSignIn(start) => {
                main.push_str(&format!(
                    "<span><a href=\"{}\">Sign in with Google</a></span>",
                    docs::escape(start)
                ));
            }
            Help::ProxySignIn(at) => {
                if let Some(at) = at {
                    main.push_str(&format!(
                        "<span><a href=\"{}\">Sign in</a></span>",
                        docs::escape(at)
                    ));
                }
            }
            Help::SignOut(out) => sign_out_link(&mut main, out.as_deref()),
            Help::CliNotAdmitted { account, sign_out } => {
                main.push_str(&format!(
                    "<span>The <code>flare</code> command cannot sign in as {} because this account is not allowed on this site. Press Ctrl-C in your terminal to stop the command, then ask the people who run this site to allow your account.</span>",
                    docs::escape(account)
                ));
                sign_out_link(&mut main, sign_out.as_deref());
            }
            Help::Retry(path) => {
                main.push_str(&format!(
                    "<span><a href=\"{}\">Retry</a></span>",
                    docs::escape(path)
                ));
            }
            Help::SharedByMe => {
                main.push_str(
                    "<span><a href=\"/mine\">Open the first page of Shared by me</a></span>",
                );
            }
        }
        main.push_str(&format!("<span class=\"mono\">{code}</span></div>"));
        Reply::html(
            status,
            Doc::new(title, Band::Flare)
                .code(code)
                .main(main)
                .finish(&Look::new(brand, headers)),
        )
    }
}

/// Adds the link to the sign-out address `out`, when there is one.
fn sign_out_link(main: &mut String, out: Option<&str>) {
    if let Some(out) = out {
        main.push_str(&format!(
            "<span><a href=\"{}\">Sign out, then sign in with another account</a></span>",
            docs::escape(out)
        ));
    }
}

/// The media type of an RFC 9457 problem document.
const PROBLEM: &str = "application/problem+json";

/// Whether the request's `Accept` header names a JSON type.
pub(crate) fn wants_json(headers: &HeaderMap) -> bool {
    headers.get_all(ACCEPT).iter().any(|value| {
        value.to_str().is_ok_and(|text| {
            text.contains("application/json") || text.contains("application/problem+json")
        })
    })
}
