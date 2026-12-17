//! The form token table, in memory behind one mutex. A row is keyed by the
//! SHA-256 of its token. An edit form's row ties the token to the session,
//! the binding, the slot, the record and the blob the form was drawn from.
//! A row of the `/cli/login` confirmation page ties it to the session and
//! the command's port, state and code, and lives at most
//! [`LOGIN_PAGE_LIFE`].

use crate::secret::{self, Digest};
use flare_core::{BindingName, Blob, RecordPath, SlotName};
use flare_render::FormToken;
use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// What a token was issued for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tied {
    /// The digest of the session secret that drew the form.
    pub(crate) session: Digest,
    /// The binding the form edits through.
    pub(crate) binding: BindingName,
    /// The slot the form edits.
    pub(crate) slot: SlotName,
    /// The record, taken from the binding's fills.
    pub(crate) path: RecordPath,
    /// The blob the form was drawn from.
    pub(crate) blob: Blob,
}

/// How long a `/cli/login` confirmation page's token works: 5 minutes,
/// the time `flare login` waits for the browser.
pub(crate) const LOGIN_PAGE_LIFE: Duration = Duration::from_secs(5 * 60);

/// What a `/cli/login` confirmation page's token was issued for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LoginPage {
    /// The digest of the session secret that drew the page.
    pub(crate) session: Digest,
    /// The command's loopback port.
    pub(crate) port: u16,
    /// The command's state.
    pub(crate) state: String,
    /// The code the command printed and the page showed.
    pub(crate) code: String,
}

/// What a row's token was issued for.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Tie {
    Edit(Tied),
    Login(LoginPage),
}

impl Tie {
    fn session(&self) -> &Digest {
        match self {
            Self::Edit(tied) => &tied.session,
            Self::Login(page) => &page.session,
        }
    }
}

#[derive(Debug)]
struct Row {
    digest: Digest,
    tied: Tie,
    issued: Instant,
}

/// The table after a panic poisoned its lock. Its routes answer 503
/// `forms::unavailable`, because a half-changed table is never read as
/// good.
#[derive(Debug)]
pub(crate) struct Unusable;

/// The form tokens this process issued, oldest first.
#[derive(Debug)]
pub(crate) struct Forms {
    rows: Mutex<VecDeque<Row>>,
    capacity: usize,
    /// The most rows one session keeps: an eighth of the table, so one
    /// session that draws many forms cannot push out another's tokens
    /// until eight sessions fill the table.
    per_session: usize,
    life: Duration,
}

impl Forms {
    /// A table of at most `capacity` rows, each living `life`. One session
    /// keeps at most an eighth of them.
    pub(crate) fn new(capacity: usize, life: Duration) -> Self {
        Self {
            rows: Mutex::new(VecDeque::new()),
            capacity,
            per_session: (capacity / 8).max(1),
            life,
        }
    }

    fn rows(&self) -> Result<MutexGuard<'_, VecDeque<Row>>, Unusable> {
        self.rows.lock().map_err(|_| Unusable)
    }

    /// How long a row tied to `tied` lives.
    fn life_of(&self, tied: &Tie) -> Duration {
        match tied {
            Tie::Edit(_) => self.life,
            Tie::Login(_) => self.life.min(LOGIN_PAGE_LIFE),
        }
    }

    /// Issues a token for an edit form tied to `tied`. A session that holds
    /// its share of rows drops its own oldest row, and a full table drops
    /// its oldest row. `None` when the system gives no random bytes or the
    /// table is unusable.
    pub(crate) fn issue(&self, tied: Tied, now: Instant) -> Option<FormToken> {
        self.issue_tie(Tie::Edit(tied), now)
    }

    /// Issues a token for a `/cli/login` confirmation page, as
    /// [`Forms::issue`] does for an edit form.
    pub(crate) fn issue_login(&self, page: LoginPage, now: Instant) -> Option<FormToken> {
        self.issue_tie(Tie::Login(page), now)
    }

    fn issue_tie(&self, tied: Tie, now: Instant) -> Option<FormToken> {
        let secret = secret::random()?;
        let mut rows = self.rows().ok()?;
        let session = *tied.session();
        let own = rows
            .iter()
            .filter(|row| row.tied.session() == &session)
            .count();
        if own >= self.per_session
            && let Some(at) = rows.iter().position(|row| row.tied.session() == &session)
        {
            rows.remove(at);
        }
        while !rows.is_empty() && rows.len() >= self.capacity {
            rows.pop_front();
        }
        rows.push_back(Row {
            digest: secret::digest_of(&secret),
            tied,
            issued: now,
        });
        Some(secret::form_token(&secret))
    }

    /// Removes the row of `token` and returns what it was tied to, when it
    /// is there and younger than its life. The token is spent either way.
    fn take_tie(&self, token: &FormToken, now: Instant) -> Result<Option<Tie>, Unusable> {
        let digest = secret::digest_of_token(token);
        let mut rows = self.rows()?;
        let Some(row) = rows
            .iter()
            .position(|row| secret::same(&row.digest, &digest))
            .and_then(|at| rows.remove(at))
        else {
            return Ok(None);
        };
        let live = now.saturating_duration_since(row.issued) < self.life_of(&row.tied);
        Ok(live.then_some(row.tied))
    }

    /// Removes the row of an edit form's `token` and returns what it was
    /// tied to, when it is there, is an edit form's and is younger than its
    /// life. The token is spent either way.
    pub(crate) fn take(&self, token: &FormToken, now: Instant) -> Result<Option<Tied>, Unusable> {
        Ok(match self.take_tie(token, now)? {
            Some(Tie::Edit(tied)) => Some(tied),
            _ => None,
        })
    }

    /// Removes the row of a confirmation page's `token` and returns what
    /// it was tied to, when it is there, is a confirmation page's and is
    /// younger than [`LOGIN_PAGE_LIFE`]. The token is spent either way, so
    /// a page answers once.
    pub(crate) fn take_login(
        &self,
        token: &FormToken,
        now: Instant,
    ) -> Result<Option<LoginPage>, Unusable> {
        Ok(match self.take_tie(token, now)? {
            Some(Tie::Login(page)) => Some(page),
            _ => None,
        })
    }

    /// Drops the rows older than their life.
    pub(crate) fn expire(&self, now: Instant) {
        if let Ok(mut rows) = self.rows() {
            rows.retain(|row| now.saturating_duration_since(row.issued) < self.life_of(&row.tied));
        }
    }
}

#[cfg(test)]
mod tests;
