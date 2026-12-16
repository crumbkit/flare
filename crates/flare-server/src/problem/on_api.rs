//! A server refusal on a path under `/api/`: the one translation from
//! [`Code`] to [`ApiCode`], and the problem document that carries it.

use super::{Code, PROBLEM, Problem};
use crate::reply::Reply;
use flare_contract::{ApiCode, ProblemDocument};
use http::StatusCode;

impl Code {
    /// The share API's code for this refusal, which is the only code a path
    /// under `/api/` answers it with. `None` is a code that only a page or
    /// a sign-in route answers.
    pub(crate) fn on_api(self) -> Option<ApiCode> {
        match self {
            Self::NotFound => Some(ApiCode::NotFound),
            Self::MethodNotAllowed => Some(ApiCode::MethodNotAllowed),
            Self::Host => Some(ApiCode::WrongHost),
            Self::Peer => Some(ApiCode::NotThisMachine),
            Self::Origin | Self::CrossSite | Self::Framed => Some(ApiCode::WrongOrigin),
            Self::HeadersTooLarge => Some(ApiCode::HeadersTooLarge),
            Self::BodyTooLarge => Some(ApiCode::BodyTooLarge),
            Self::UploadTooLarge => Some(ApiCode::UploadTooLarge),
            Self::Slow => Some(ApiCode::SlowBody),
            Self::BadBody => Some(ApiCode::UnreadableBody),
            Self::BadCredential => Some(ApiCode::BadCredential),
            Self::ServerBusy => Some(ApiCode::ServerBusy),
            Self::Deadline => Some(ApiCode::ServerDeadline),
            Self::Fault => Some(ApiCode::ServerFault),
            Self::BadName
            | Self::BadQuery
            | Self::ListLinkStale
            | Self::NotFramed
            | Self::UnsupportedType
            | Self::SignInNeeded
            | Self::ProxyRefused
            | Self::NotAdmitted
            | Self::Denied
            | Self::AuthUnavailable
            | Self::NeedsSession
            | Self::TokenUnknown
            | Self::TokenMismatch
            | Self::FormsUnavailable
            | Self::BindingChanged
            | Self::BadPost
            | Self::Refused
            | Self::Conflict
            | Self::RecordsBusy
            | Self::RecordNotFound
            | Self::PageNotFound
            | Self::BindingNotFound
            | Self::ShareNotFound
            | Self::SharesUnavailable
            | Self::UsageAdminsOnly
            | Self::UsageUnavailable
            | Self::UsageDeadline
            | Self::UsageTooManyItems
            | Self::CannotRender
            | Self::BoardUnavailable
            | Self::LaunchRefused
            | Self::NeedsBearer
            | Self::TooManyCodes
            | Self::LaunchUnavailable
            | Self::OidcRefused
            | Self::OidcUnavailable
            | Self::BadReturn
            | Self::HandoverUnknown => None,
        }
    }
}

impl Problem {
    /// The reply on a path under `/api/`, whatever the request's `Accept`
    /// says: the problem document of the code that [`Code::on_api`] gives,
    /// on the deployment at `origin`. A code that no API route can answer
    /// is a fault of the server, so it is logged and answers
    /// [`ApiCode::ServerFault`].
    pub(crate) fn api_reply(&self, origin: &str) -> Reply {
        let code = self.code.on_api().unwrap_or_else(|| {
            tracing::error!(
                code = self.code.text(),
                "an API path met a page's refusal; answered 500"
            );
            ApiCode::ServerFault
        });
        document_reply(&ProblemDocument::new(code, origin))
    }
}

/// The share API's problem document `document` as a reply.
pub(crate) fn document_reply(document: &ProblemDocument) -> Reply {
    let status = StatusCode::from_u16(document.status).unwrap_or(StatusCode::BAD_REQUEST);
    let body = serde_json::to_string(document).unwrap_or_default();
    Reply::with_body(status, PROBLEM, body)
}

#[cfg(test)]
mod tests;
