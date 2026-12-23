//! The token of a `/cli/login` confirmation page, which the page's form
//! carries and any instance of the site can open.
//!
//! The token is sealed with AES-256-GCM under a key that HKDF-SHA256
//! derives from the site's sealing key, the same keys that seal the content
//! host's view tokens, with the info `flare-cli-login-page-v1` and the same
//! text as the associated data, so a view token does not open as a page
//! token or the other way round. The plain text is JSON with the purpose
//! `cli-login-page`, which [`LoginPages::opened`] checks too, the SHA-256 of
//! the session secret that drew the page, the command's port, state and
//! printed code, and the time the page was drawn.
//!
//! A token works for [`PAGE_LIFE`] after the page was drawn, under any key
//! that `SealingKeys::get` still reads. A key stays readable for an hour
//! after the next key is written, so a rotation inside a page's 5 minutes
//! leaves the page working. A store that no longer reads the key makes the
//! page answer the expired page.
//!
//! Each instance remembers the tokens that it took, for [`PAGE_LIFE`] and at
//! most [`TAKEN`] of them, and refuses a second post of one. Another
//! instance does not know that a token was taken, so one-use is best effort:
//! a repeated post that reaches a second instance within the 5 minutes
//! issues a second login code for the same person to the same port.

use crate::content::ViewKeys;
use crate::content::token::{open_with, seal_with, split};
use crate::secret::{self, Digest};
use crate::sharing::LoginState;
use aws_lc_rs::rand;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use flare_core::{KeyBytes, KeyId, SealingKeys, Timestamp};
use secrecy::zeroize::Zeroize as _;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// How long a confirmation page works, in seconds: the 5 minutes that
/// `flare login` waits.
pub(crate) const PAGE_LIFE: u64 = 5 * 60;

/// How far ahead of this instance's clock a page's drawn time may lie, in
/// seconds, so instances whose clocks differ a little agree.
const AHEAD: u64 = 60;

/// The info of the key derivation and the associated data of the seal.
const LABEL: &[u8] = b"flare-cli-login-page-v1";

/// The purpose the plain text names.
const PURPOSE: &str = "cli-login-page";

/// The most taken tokens one instance remembers.
const TAKEN: usize = 4096;

/// What a confirmation page's token says. Its `Debug` names the port
/// alone, so a log line or a failing test prints no session digest, state
/// or code.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct LoginPage {
    /// The SHA-256 of the session secret that drew the page.
    pub(crate) session: Digest,
    /// The command's loopback port.
    pub(crate) port: u16,
    /// The command's state.
    pub(crate) state: LoginState,
    /// The code the command printed and the page showed.
    pub(crate) code: String,
}

impl std::fmt::Debug for LoginPage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LoginPage")
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

/// Why a token could not be sealed or opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PageFailure {
    /// The token does not open, is not a page token, is older than
    /// [`PAGE_LIFE`], or was already taken here.
    Spent,
    /// The key store did not answer, or the system has no randomness.
    Unavailable,
}

/// The site's confirmation-page tokens: the keys that seal them and the
/// tokens this instance took.
pub(crate) struct LoginPages {
    keys: Arc<dyn ViewKeys>,
    /// The SHA-256 of the sealed text of each token taken here, after its
    /// key id, and the time it was taken, oldest first.
    taken: Mutex<VecDeque<(Digest, u64)>>,
}

impl LoginPages {
    /// The pages sealed under keys from `keys`.
    pub(crate) fn new(keys: impl SealingKeys + 'static) -> Self {
        Self {
            keys: Arc::new(keys),
            taken: Mutex::new(VecDeque::new()),
        }
    }

    /// A fresh 32 bytes for a store call that may write a key.
    fn fresh() -> Result<KeyBytes, PageFailure> {
        let mut bytes = [0_u8; 32];
        rand::fill(&mut bytes).map_err(|_| PageFailure::Unavailable)?;
        let key = KeyBytes::new(bytes);
        bytes.zeroize();
        Ok(key)
    }

    /// The token of `page`, drawn at `now` seconds since 1970. A key 30
    /// days old or more is rotated first, as a view token's mint does.
    pub(crate) async fn seal(&self, page: &LoginPage, now: u64) -> Result<String, PageFailure> {
        let stamped = Timestamp::from_secs(now);
        let unavailable = |_| PageFailure::Unavailable;
        let mut key = self
            .keys
            .current(Self::fresh()?, stamped)
            .await
            .map_err(unavailable)?;
        if key.is_due(stamped) {
            key = self
                .keys
                .rotate(Self::fresh()?, stamped)
                .await
                .map_err(unavailable)?;
        }
        let plain = json!({
            "t": PURPOSE,
            "s": URL_SAFE_NO_PAD.encode(page.session),
            "p": page.port,
            "a": page.state.as_str(),
            "c": page.code,
            "i": now,
        });
        seal_with(&key, LABEL, plain.to_string().into_bytes()).ok_or(PageFailure::Unavailable)
    }

    /// [`LoginPages::opened`] without the sealed text. The server only
    /// takes a page, so only the tests call this.
    #[cfg(test)]
    pub(crate) async fn open(&self, text: &str, now: u64) -> Result<LoginPage, PageFailure> {
        self.opened(text, now).await.map(|(page, _)| page)
    }

    /// What the token `text` says at `now` seconds since 1970, and its
    /// sealed text after the key id, when its key id is written in its one
    /// decimal form, it opens under a key the store still reads, names this
    /// purpose, and was drawn less than [`PAGE_LIFE`] ago.
    async fn opened<'a>(
        &self,
        text: &'a str,
        now: u64,
    ) -> Result<(LoginPage, &'a str), PageFailure> {
        let (number, body) = split(text).ok_or(PageFailure::Spent)?;
        // "01" or "+1" parses as 1: only the one spelling of a key id
        // opens, so one page has one token text.
        let written = text.split_once('.').map_or("", |(id, _)| id);
        if written != number.to_string() {
            return Err(PageFailure::Spent);
        }
        let id = KeyId::new(number).ok_or(PageFailure::Spent)?;
        let key = self
            .keys
            .get(id, Timestamp::from_secs(now))
            .await
            .map_err(|_| PageFailure::Unavailable)?
            .ok_or(PageFailure::Spent)?;
        let plain = open_with(&key, LABEL, body).ok_or(PageFailure::Spent)?;
        let (page, drawn) = parse(&plain).ok_or(PageFailure::Spent)?;
        let live = drawn <= now.saturating_add(AHEAD) && now < drawn.saturating_add(PAGE_LIFE);
        live.then_some((page, body)).ok_or(PageFailure::Spent)
    }

    /// Opens `text` as [`LoginPages::opened`] does, checks that the session
    /// whose digest is `session` drew it, and only then marks it taken on
    /// this instance, so a post from another session leaves the page
    /// working. A token this instance took before is [`PageFailure::Spent`].
    pub(crate) async fn take(
        &self,
        text: &str,
        session: &Digest,
        now: u64,
    ) -> Result<LoginPage, PageFailure> {
        let (page, body) = self.opened(text, now).await?;
        if !secret::same(&page.session, session) {
            return Err(PageFailure::Spent);
        }
        let digest = secret::digest_of_text(body);
        let mut taken =
            flare_core::lock::held(&self.taken).map_err(|_| PageFailure::Unavailable)?;
        taken.retain(|(_, at)| now < at.saturating_add(PAGE_LIFE.saturating_add(AHEAD)));
        if taken.iter().any(|(seen, _)| secret::same(seen, &digest)) {
            return Err(PageFailure::Spent);
        }
        if taken.len() >= TAKEN {
            taken.pop_front();
        }
        taken.push_back((digest, now));
        Ok(page)
    }
}

/// The page and its drawn time in the plain text `plain`, or `None` when
/// it is not a page token's.
fn parse(plain: &[u8]) -> Option<(LoginPage, u64)> {
    let value: Value = serde_json::from_slice(plain).ok()?;
    let text = |name: &str| value.get(name).and_then(Value::as_str);
    if text("t") != Some(PURPOSE) {
        return None;
    }
    let session: Digest = URL_SAFE_NO_PAD.decode(text("s")?).ok()?.try_into().ok()?;
    let port = value
        .get("p")
        .and_then(Value::as_u64)
        .and_then(|port| u16::try_from(port).ok())
        .filter(|port| *port != 0)?;
    let page = LoginPage {
        session,
        port,
        state: LoginState::try_from(text("a")?).ok()?,
        code: text("c")?.to_owned(),
    };
    Some((page, value.get("i").and_then(Value::as_u64)?))
}

#[cfg(test)]
mod tests;
