//! flare-server driven through a real listener on a free port, with
//! memory stores, a raw HTTP/1.1 client and, for OpenID Connect, the fake
//! provider of flare-auth-oidc's tests, and behind a single sign-on
//! proxy, its fake proxy issuer.
#![cfg(test)]
#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "BASE-5: test code"))]

#[path = "../../flare-auth-oidc/tests/support/fake_provider.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::missing_errors_doc,
    clippy::must_use_candidate,
    reason = "the fake provider is test support: it panics on a broken fixture, and each test reads what it returns"
)]
pub mod fake_provider;

#[path = "../../flare-auth-oidc/tests/support/fake_proxy.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "the fake proxy issuer is test support: it panics on a broken fixture, and each test reads what it returns"
)]
pub mod fake_proxy;

#[path = "support/scratch.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::new_without_default,
    reason = "the scratch directory is shared test support, which panics on a broken fixture"
)]
pub mod scratch;

#[path = "support/harness.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "the harness is test support: it panics on a broken fixture, and each test reads what it returns"
)]
pub mod harness;

#[path = "support/hosted.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "the hosted harness is test support: it panics on a broken fixture, and each test reads what it returns"
)]
pub mod hosted;

#[path = "support/tls_front.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "the TLS front is test support: it panics on a broken fixture"
)]
pub mod tls_front;

#[path = "support/faulty.rs"]
pub mod faulty;

#[path = "support/journey.rs"]
pub mod journey;

#[path = "support/proxied.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "the proxied harness is test support: it panics on a broken fixture, and each test reads what it returns"
)]
pub mod proxied;

#[path = "support/api.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "the API harness is test support: it panics on a broken fixture, and each test reads what it returns"
)]
pub mod api;

#[path = "server/access.rs"]
mod access;
#[path = "server/admit.rs"]
mod admit;
#[path = "server/anchors.rs"]
mod anchors;
#[path = "server/api_refusals.rs"]
mod api_refusals;
#[path = "server/api.rs"]
mod api_routes;
#[path = "server/brand.rs"]
mod brand;
#[path = "server/cli_login.rs"]
mod cli_login;
#[path = "server/comments.rs"]
mod comments;
#[path = "server/compare.rs"]
mod compare;
#[path = "server/delete.rs"]
mod delete;
#[path = "server/document.rs"]
mod document;
#[path = "server/domain_rule.rs"]
mod domain_rule;
#[path = "server/headers.rs"]
mod headers;
#[path = "server/hosted_sign_in.rs"]
mod hosted_sign_in;
#[path = "server/hosted.rs"]
mod hosted_site;
#[path = "server/html.rs"]
mod html;
#[path = "server/images.rs"]
mod images;
#[path = "server/inbox.rs"]
mod inbox;
#[path = "server/journeys.rs"]
mod journeys;
#[path = "server/limits.rs"]
mod limits;
#[path = "server/malformed_ids.rs"]
mod malformed_ids;
#[path = "server/mine.rs"]
mod mine;
#[path = "server/process.rs"]
mod process;
#[path = "server/proxied.rs"]
mod proxied_site;
#[path = "server/reading.rs"]
mod reading;
#[path = "server/ready.rs"]
mod ready;
#[path = "server/responses.rs"]
mod responses;
#[path = "server/search.rs"]
mod search;
#[path = "server/sharing_dialog.rs"]
mod sharing_dialog;
#[path = "server/sign_out.rs"]
mod sign_out;
#[path = "server/teams.rs"]
mod teams;
#[path = "server/teams_directory.rs"]
mod teams_directory;
#[path = "server/told.rs"]
mod told;
#[path = "server/usage.rs"]
mod usage;
#[path = "server/versions.rs"]
mod versions;
