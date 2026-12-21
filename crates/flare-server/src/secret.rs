//! The server's secrets: the sealed token of a `/cli/login` confirmation
//! page, the session cookie of an OpenID Connect sign-in and the
//! kept-state cookie (BASE-24). This file is the only one in the crate's
//! source, apart from unit tests, that calls `expose_secret`. It composes
//! every `Set-Cookie` that carries a secret, and every `__Host-` cookie,
//! set or cleared.
//!
//! The tables keep only SHA-256 digests. A secret leaves the process only
//! in a `Set-Cookie` header and a form's hidden input, each composed here.

use aws_lc_rs::digest;
use flare_auth_oidc::KeptState;
use flare_core::Credential;
use flare_render::FormToken;
use secrecy::{ExposeSecret as _, SecretString};
use std::time::Duration;

/// A SHA-256 digest, the key of every table.
pub(crate) type Digest = [u8; 32];

/// The SHA-256 of `text`.
pub(crate) fn sha256(text: &[u8]) -> Digest {
    let mut out = [0_u8; 32];
    out.copy_from_slice(digest::digest(&digest::SHA256, text).as_ref());
    out
}

/// The digest of a secret.
pub(crate) fn digest_of(secret: &SecretString) -> Digest {
    sha256(secret.expose_secret().as_bytes())
}

/// The digest of a session credential's secret; `None` for a bearer token.
pub(crate) fn session_digest(credential: &Credential) -> Option<Digest> {
    match credential {
        Credential::Session(secret) => Some(digest_of(secret)),
        _ => None,
    }
}

/// The hidden input that carries `token` in a form the server draws
/// itself. A token is base64url, so its value needs no escaping.
pub(crate) fn hidden_token(token: &FormToken) -> String {
    format!(
        "<input type=\"hidden\" name=\"token\" value=\"{}\">",
        token.expose_secret()
    )
}

/// The text of a `/cli/login` confirmation page's sealed token, which its
/// form carries in place of a form-table token.
pub(crate) fn sealed_text(token: &FormToken) -> &str {
    token.expose_secret()
}

/// The digest of a code as a request carries it.
pub(crate) fn digest_of_text(text: &str) -> Digest {
    sha256(text.as_bytes())
}

/// Whether two digests are equal, compared in constant time.
pub(crate) fn same(one: &Digest, other: &Digest) -> bool {
    aws_lc_rs::constant_time::verify_slices_are_equal(one, other).is_ok()
}

/// The name of the hosted site's session cookie. The `__Host-` prefix makes
/// a browser accept it only with `Secure`, `Path=/` and no `Domain`, so no
/// other host, a subdomain included, can set it.
pub(crate) const HOSTED_SESSION_COOKIE: &str = "__Host-flare_session";

/// The name of the hosted site's kept-state cookie.
pub(crate) const HOSTED_KEPT_COOKIE: &str = "__Host-flare_oidc_state";

/// The `Set-Cookie` value that carries a session on the hosted site:
/// `Secure`, `HttpOnly`, `SameSite=Lax` so links opened from other sites
/// carry it, for as long as the session lives.
pub(crate) fn hosted_session_cookie(secret: &SecretString, max_age: Duration) -> String {
    format!(
        "{HOSTED_SESSION_COOKIE}={}; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age={}",
        secret.expose_secret(),
        max_age.as_secs()
    )
}

/// The `Set-Cookie` value that keeps a sealed sign-in on the hosted site
/// until the callback, for 600 seconds.
pub(crate) fn hosted_kept_cookie(kept: &KeptState) -> String {
    format!(
        "{HOSTED_KEPT_COOKIE}={}; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=600",
        kept.expose()
    )
}

/// The `Set-Cookie` value that clears the hosted kept-state cookie, with
/// the attributes that set it.
pub(crate) const HOSTED_CLEAR_KEPT: &str =
    "__Host-flare_oidc_state=; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=0";
