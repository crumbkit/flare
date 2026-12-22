use super::Code;
use http::StatusCode;

/// The name of each code. The match names every code, so a new one fails
/// to compile here until it and the table below list it.
fn listed(code: Code) -> &'static str {
    match code {
        Code::NotFound => "NotFound",
        Code::MethodNotAllowed => "MethodNotAllowed",
        Code::BadQuery => "BadQuery",
        Code::ListLinkStale => "ListLinkStale",
        Code::Host => "Host",
        Code::Origin => "Origin",
        Code::CrossSite => "CrossSite",
        Code::Framed => "Framed",
        Code::NotFramed => "NotFramed",
        Code::HeadersTooLarge => "HeadersTooLarge",
        Code::BodyTooLarge => "BodyTooLarge",
        Code::UploadTooLarge => "UploadTooLarge",
        Code::Slow => "Slow",
        Code::BadBody => "BadBody",
        Code::SignInNeeded => "SignInNeeded",
        Code::BadCredential => "BadCredential",
        Code::ProxyRefused => "ProxyRefused",
        Code::NotAdmitted => "NotAdmitted",
        Code::AuthUnavailable => "AuthUnavailable",
        Code::FormsUnavailable => "FormsUnavailable",
        Code::BadPost => "BadPost",
        Code::ShareNotFound => "ShareNotFound",
        Code::SharesUnavailable => "SharesUnavailable",
        Code::UsageAdminsOnly => "UsageAdminsOnly",
        Code::UsageUnavailable => "UsageUnavailable",
        Code::UsageDeadline => "UsageDeadline",
        Code::UsageTooManyItems => "UsageTooManyItems",
        Code::CannotRender => "CannotRender",
        Code::OidcRefused => "OidcRefused",
        Code::OidcUnavailable => "OidcUnavailable",
        Code::BadReturn => "BadReturn",
        Code::ServerBusy => "ServerBusy",
        Code::NotReady => "NotReady",
        Code::Deadline => "Deadline",
        Code::Fault => "Fault",
    }
}

#[test]
fn every_code_of_the_server_answers_its_own_status_and_stable_text() {
    let table = [
        (Code::NotFound, StatusCode::NOT_FOUND, "request::not_found"),
        (
            Code::MethodNotAllowed,
            StatusCode::METHOD_NOT_ALLOWED,
            "request::method_not_allowed",
        ),
        (
            Code::BadQuery,
            StatusCode::BAD_REQUEST,
            "request::bad_query",
        ),
        (
            Code::ListLinkStale,
            StatusCode::BAD_REQUEST,
            "request::bad_query",
        ),
        (Code::Host, StatusCode::FORBIDDEN, "request::host"),
        (Code::Origin, StatusCode::FORBIDDEN, "request::origin"),
        (
            Code::CrossSite,
            StatusCode::FORBIDDEN,
            "request::cross_site",
        ),
        (Code::Framed, StatusCode::FORBIDDEN, "request::framed"),
        (
            Code::NotFramed,
            StatusCode::FORBIDDEN,
            "content::not_framed",
        ),
        (
            Code::HeadersTooLarge,
            StatusCode::REQUEST_HEADER_FIELDS_TOO_LARGE,
            "request::headers_too_large",
        ),
        (
            Code::BodyTooLarge,
            StatusCode::PAYLOAD_TOO_LARGE,
            "request::body_too_large",
        ),
        (
            Code::UploadTooLarge,
            StatusCode::PAYLOAD_TOO_LARGE,
            "request::body_too_large",
        ),
        (Code::Slow, StatusCode::REQUEST_TIMEOUT, "request::slow"),
        (Code::BadBody, StatusCode::BAD_REQUEST, "request::bad_body"),
        (
            Code::SignInNeeded,
            StatusCode::UNAUTHORIZED,
            "auth::sign_in_needed",
        ),
        (
            Code::BadCredential,
            StatusCode::UNAUTHORIZED,
            "auth::bad_credential",
        ),
        (
            Code::ProxyRefused,
            StatusCode::UNAUTHORIZED,
            "auth::proxy_refused",
        ),
        (
            Code::NotAdmitted,
            StatusCode::FORBIDDEN,
            "auth::not_admitted",
        ),
        (
            Code::AuthUnavailable,
            StatusCode::SERVICE_UNAVAILABLE,
            "auth::unavailable",
        ),
        (
            Code::FormsUnavailable,
            StatusCode::SERVICE_UNAVAILABLE,
            "forms::unavailable",
        ),
        (Code::BadPost, StatusCode::BAD_REQUEST, "forms::bad_post"),
        (
            Code::ShareNotFound,
            StatusCode::NOT_FOUND,
            "shares::not_found",
        ),
        (
            Code::SharesUnavailable,
            StatusCode::SERVICE_UNAVAILABLE,
            "shares::unavailable",
        ),
        (
            Code::UsageAdminsOnly,
            StatusCode::FORBIDDEN,
            "usage::admins_only",
        ),
        (
            Code::UsageUnavailable,
            StatusCode::SERVICE_UNAVAILABLE,
            "usage::unavailable",
        ),
        (
            Code::UsageDeadline,
            StatusCode::SERVICE_UNAVAILABLE,
            "usage::unavailable",
        ),
        (
            Code::UsageTooManyItems,
            StatusCode::SERVICE_UNAVAILABLE,
            "usage::unavailable",
        ),
        (
            Code::CannotRender,
            StatusCode::INTERNAL_SERVER_ERROR,
            "pages::cannot_render",
        ),
        (Code::OidcRefused, StatusCode::FORBIDDEN, "oidc::refused"),
        (
            Code::OidcUnavailable,
            StatusCode::SERVICE_UNAVAILABLE,
            "oidc::unavailable",
        ),
        (Code::BadReturn, StatusCode::BAD_REQUEST, "oidc::bad_return"),
        (
            Code::ServerBusy,
            StatusCode::SERVICE_UNAVAILABLE,
            "server::busy",
        ),
        (
            Code::NotReady,
            StatusCode::SERVICE_UNAVAILABLE,
            "server::not_ready",
        ),
        (
            Code::Deadline,
            StatusCode::SERVICE_UNAVAILABLE,
            "server::deadline",
        ),
        (
            Code::Fault,
            StatusCode::INTERNAL_SERVER_ERROR,
            "server::fault",
        ),
    ];
    for (code, status, text) in table {
        assert_eq!(listed(code), format!("{code:?}"));
        let (answered, spelled, title) = code.facts();
        assert_eq!((answered, spelled), (status, text), "{code:?}");
        assert!(!title.is_empty(), "{code:?} has a title");
    }
    assert_eq!(table.len(), 35);
}
