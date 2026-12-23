//! The view token: what the reading page puts in the frame's address and the
//! content host opens.
//!
//! The token is `<key id>.<base64url of a 12-byte random nonce and the
//! ciphertext>`, sealed with AES-256-GCM under a key that HKDF-SHA256 derives
//! from a sealing key, with the info `flare-view-v1` and the same text as
//! the associated data. The plain text is JSON that names the share, the
//! version, the viewer, the domain whose `domain` rule admitted the viewer
//! if one did, and the issue and expiry times.
//!
//! Shortcut: the token carries the viewer's principal id, person and
//! verified address, so the content host can read the share as the viewer
//! without a session. A token is a bearer value for 10 minutes and is not
//! single-use, so a reload of the frame works. A store of used tokens would
//! make it single-use and would cost a write for each page view.

use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use aws_lc_rs::hkdf::{HKDF_SHA256, Salt};
use aws_lc_rs::rand;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use flare_core::{
    Email, MailDomain, Person, Principal, PrincipalId, SealingKey, ShareId, ShareVersion,
};
use serde::Deserialize;
use serde_json::json;

/// How long a token works, in seconds.
pub(crate) const LIFETIME: u64 = 10 * 60;

/// How far ahead of the clock a token's issue time may lie, in seconds.
const AHEAD: u64 = 60;

/// The info of the key derivation and the associated data of the seal.
const LABEL: &[u8] = b"flare-view-v1";

/// What a token says: a viewer may read one version of one share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Claims {
    pub(crate) share: ShareId,
    pub(crate) version: ShareVersion,
    pub(crate) viewer: Principal,
}

/// Why a token does not open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refused {
    /// The token is malformed, names an unreadable key, does not open, or
    /// was issued in the future.
    Invalid,
    /// The token opened and its expiry has passed.
    Expired,
}

/// The key that seals tokens labelled `label`, derived from `key`.
fn derived(key: &SealingKey, label: &[u8]) -> Option<LessSafeKey> {
    let mut bytes = [0_u8; 32];
    let prk = Salt::new(HKDF_SHA256, &[]).extract(key.bytes.expose());
    prk.expand(&[label], HKDF_SHA256)
        .ok()?
        .fill(&mut bytes)
        .ok()?;
    UnboundKey::new(&AES_256_GCM, &bytes)
        .ok()
        .map(LessSafeKey::new)
}

/// The JSON that a token seals.
fn plain(claims: &Claims, issued: u64) -> Vec<u8> {
    let viewer = &claims.viewer;
    json!({
        "s": claims.share.as_str(),
        "v": claims.version.get(),
        "p": viewer.id().as_str(),
        "w": viewer.person().map(Person::as_str),
        "m": viewer.email().map(Email::as_str),
        "d": viewer.admit_domain().map(MailDomain::as_str),
        "i": issued,
        "x": issued.saturating_add(LIFETIME),
    })
    .to_string()
    .into_bytes()
}

/// Seals `claims`, issued at `issued` seconds since 1970, under `key`.
pub(crate) fn seal(key: &SealingKey, claims: &Claims, issued: u64) -> Option<String> {
    seal_with(key, LABEL, plain(claims, issued))
}

/// Seals `plain` under the key that `key` and `label` derive, with `label`
/// as the associated data: `<key id>.<base64url of the nonce and the
/// ciphertext>`. A token sealed with one label does not open with another.
pub(crate) fn seal_with(key: &SealingKey, label: &[u8], plain: Vec<u8>) -> Option<String> {
    let aead = derived(key, label)?;
    let mut nonce = [0_u8; NONCE_LEN];
    rand::fill(&mut nonce).ok()?;
    let mut sealed = plain;
    aead.seal_in_place_append_tag(
        Nonce::assume_unique_for_key(nonce),
        Aad::from(label),
        &mut sealed,
    )
    .ok()?;
    let mut value = nonce.to_vec();
    value.extend_from_slice(&sealed);
    Some(format!(
        "{}.{}",
        key.id.get(),
        URL_SAFE_NO_PAD.encode(value)
    ))
}

/// The plain text of `body`, the text after a token's key id, sealed by
/// [`seal_with`] under `key` and `label`, or `None` when it does not open.
pub(crate) fn open_with(key: &SealingKey, label: &[u8], body: &str) -> Option<Vec<u8>> {
    let mut bytes = URL_SAFE_NO_PAD.decode(body).ok()?;
    let aead = derived(key, label)?;
    let (nonce, sealed) = bytes.split_at_mut_checked(NONCE_LEN)?;
    let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
    let plain = aead.open_in_place(nonce, Aad::from(label), sealed).ok()?;
    Some(plain.to_vec())
}

/// The key id that `token` names, and the text after it.
pub(crate) fn split(token: &str) -> Option<(u32, &str)> {
    let (id, body) = token.split_once('.')?;
    Some((id.parse().ok()?, body))
}

/// The plain text a token seals, as [`plain`] writes it. A field that is
/// `null` or absent is `None`; any other field of the wrong JSON type
/// refuses the token.
#[derive(Deserialize)]
struct Sealed {
    /// The share id.
    s: String,
    /// The version number.
    v: u32,
    /// The viewer's principal id.
    p: String,
    /// The viewer's person, if the viewer has one.
    w: Option<String>,
    /// The viewer's verified address, if the viewer has one.
    m: Option<String>,
    /// The domain whose `domain` rule admitted the viewer, if one did.
    d: Option<String>,
    /// The issue time, in seconds since 1970.
    i: u64,
    /// The expiry time, in seconds since 1970.
    x: u64,
}

/// Parses `text` with `parse`, refusing the token when it fails.
fn parsed<'a, T, E>(
    text: &'a str,
    parse: impl FnOnce(&'a str) -> Result<T, E>,
) -> Result<T, Refused> {
    parse(text).map_err(|_| Refused::Invalid)
}

/// Opens the text after the key id under `key`, at `now` seconds since 1970.
/// Every value the token names must parse, or the token is refused.
pub(crate) fn open(key: &SealingKey, body: &str, now: u64) -> Result<Claims, Refused> {
    let plain = open_with(key, LABEL, body).ok_or(Refused::Invalid)?;
    let sealed: Sealed = serde_json::from_slice(&plain).map_err(|_| Refused::Invalid)?;
    if sealed.i > now.saturating_add(AHEAD) {
        return Err(Refused::Invalid);
    }
    if now >= sealed.x {
        return Err(Refused::Expired);
    }
    let id = parsed(&sealed.p, PrincipalId::try_from)?;
    let email = sealed
        .m
        .as_deref()
        .map(|text| parsed(text, Email::try_from))
        .transpose()?;
    let admit_domain = sealed
        .d
        .as_deref()
        .map(|text| parsed(text, MailDomain::try_from))
        .transpose()?;
    let viewer = match sealed.w.as_deref() {
        Some(text) => Principal::with_person(id, parsed(text, Person::try_from)?, email),
        None => Principal::new(id),
    }
    .with_admit_domain(admit_domain);
    Ok(Claims {
        share: parsed(&sealed.s, ShareId::try_from)?,
        version: ShareVersion::try_from(sealed.v).map_err(|_| Refused::Invalid)?,
        viewer,
    })
}

#[cfg(test)]
mod tests;
