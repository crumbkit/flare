//! The in-memory [`TokenStore`].

use super::{MemorySessionStore, locked};
use crate::store::{TokenStore, TokenStoreError};
use crate::{
    Digest, LoginCode, NewToken, Person, SpendMark, SpentCode, StoredToken, Timestamp, TokenId,
    UsedCode,
};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// A login code and the mark of the use that spent it, if one did.
struct Code {
    code: LoginCode,
    used_by: Option<SpendMark>,
}

#[derive(Default)]
struct State {
    codes: BTreeMap<Digest, Code>,
    tokens: BTreeMap<TokenId, StoredToken>,
    /// The number in the next use's mark.
    marks: u64,
}

/// A [`TokenStore`] that keeps its codes and tokens in memory. Every
/// operation is one step under one lock.
///
/// A store from [`MemoryTokenStore::fenced_by`] checks a code's session
/// in the session store it was given, under that store's lock too. A store
/// from [`MemoryTokenStore::new`] has no session store to check, so it
/// issues a code that names a session as one that names none.
#[derive(Default)]
pub struct MemoryTokenStore {
    state: Mutex<State>,
    sessions: Option<Arc<MemorySessionStore>>,
}

impl std::fmt::Debug for MemoryTokenStore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MemoryTokenStore")
            .finish_non_exhaustive()
    }
}

impl MemoryTokenStore {
    /// Builds an empty store that checks no session.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds an empty store that issues a code only while the session it
    /// names is in `sessions`.
    #[must_use]
    pub fn fenced_by(sessions: Arc<MemorySessionStore>) -> Self {
        Self {
            state: Mutex::default(),
            sessions: Some(sessions),
        }
    }
}

impl TokenStore for MemoryTokenStore {
    async fn issue_code(
        &self,
        code: LoginCode,
        session: Option<Digest>,
    ) -> Result<(), TokenStoreError> {
        let mut state = locked(&self.state).ok_or(TokenStoreError::Unavailable)?;
        // The session store's lock is held until the code is written, so a
        // removal of the session lands wholly before or wholly after.
        let sessions = match &self.sessions {
            Some(store) => Some(locked(&store.sessions).ok_or(TokenStoreError::Unavailable)?),
            None => None,
        };
        if let (Some(digest), Some(sessions)) = (session, &sessions)
            && !sessions.contains_key(&digest)
        {
            return Err(TokenStoreError::SessionEnded);
        }
        if state.codes.contains_key(code.digest()) {
            return Err(TokenStoreError::Taken);
        }
        state.codes.insert(
            *code.digest(),
            Code {
                code,
                used_by: None,
            },
        );
        Ok(())
    }

    async fn use_code(
        &self,
        digest: &Digest,
        now: Timestamp,
    ) -> Result<(UsedCode, SpentCode), TokenStoreError> {
        let mut state = locked(&self.state).ok_or(TokenStoreError::Unavailable)?;
        state.marks = state.marks.saturating_add(1);
        let mark = SpendMark::new(state.marks.to_string());
        let entry = state
            .codes
            .get_mut(digest)
            .ok_or(TokenStoreError::CodeRefused)?;
        if entry.used_by.is_some() || !entry.code.is_live(now) {
            return Err(TokenStoreError::CodeRefused);
        }
        entry.used_by = Some(mark.clone());
        Ok((entry.code.used(), SpentCode::new(*digest, mark)))
    }

    async fn create(
        &self,
        token: NewToken,
        spent: &SpentCode,
    ) -> Result<Option<TokenId>, TokenStoreError> {
        let mut state = locked(&self.state).ok_or(TokenStoreError::Unavailable)?;
        let held = state
            .codes
            .get(spent.digest())
            .and_then(|code| code.used_by.as_ref());
        if held != Some(spent.mark()) {
            return Err(TokenStoreError::CodeRefused);
        }
        if state.tokens.contains_key(token.id()) {
            return Err(TokenStoreError::Taken);
        }
        let created = token.created();
        let previous = state
            .tokens
            .values()
            .find(|old| {
                old.owner() == token.owner()
                    && old.label() == token.label()
                    && old.revoked().is_none()
            })
            .map(|old| old.id().clone());
        if let Some(id) = &previous
            && let Some(old) = state.tokens.remove(id)
        {
            state.tokens.insert(id.clone(), old.revoked_at(created));
        }
        state.tokens.insert(token.id().clone(), token.stored());
        Ok(previous)
    }

    async fn get(&self, id: &TokenId) -> Result<StoredToken, TokenStoreError> {
        let state = locked(&self.state).ok_or(TokenStoreError::Unavailable)?;
        state
            .tokens
            .get(id)
            .cloned()
            .ok_or(TokenStoreError::NotFound)
    }

    async fn revoke(
        &self,
        id: &TokenId,
        owner: &Person,
        at: Timestamp,
    ) -> Result<(), TokenStoreError> {
        let mut state = locked(&self.state).ok_or(TokenStoreError::Unavailable)?;
        let token = state.tokens.remove(id).ok_or(TokenStoreError::NotFound)?;
        if token.owner() != owner {
            state.tokens.insert(id.clone(), token);
            return Err(TokenStoreError::NotFound);
        }
        state.tokens.insert(id.clone(), token.revoked_at(at));
        Ok(())
    }

    async fn active_of(&self, owner: &Person) -> Result<Vec<TokenId>, TokenStoreError> {
        let state = locked(&self.state).ok_or(TokenStoreError::Unavailable)?;
        Ok(state
            .tokens
            .values()
            .filter(|token| token.owner() == owner && token.revoked().is_none())
            .map(|token| token.id().clone())
            .collect())
    }

    async fn codes_of(&self, owner: &Person) -> Result<Vec<Digest>, TokenStoreError> {
        let state = locked(&self.state).ok_or(TokenStoreError::Unavailable)?;
        Ok(state
            .codes
            .iter()
            .filter(|(_, held)| held.code.owner() == owner)
            .map(|(digest, _)| *digest)
            .collect())
    }

    async fn remove_code(&self, digest: &Digest) -> Result<(), TokenStoreError> {
        let mut state = locked(&self.state).ok_or(TokenStoreError::Unavailable)?;
        state.codes.remove(digest);
        Ok(())
    }
}
