//! A sign-out that a store stops at each of its calls in turn, and the run
//! after it, which finishes the work and counts only what it changed.

use super::{Stepped, code_for, person, sign_in, stores, tokens_for, unrevoked};
use crate::contract::block_on;
use crate::memory::{MemorySessionStore, MemoryTokenStore};
use crate::people::{SignOutError, sign_out};
use crate::session::{NewSession, SessionRule};
use crate::{
    Digest, LoginCode, NewToken, Person, Principal, PrincipalId, SessionStore, SessionStoreError,
    SpentCode, StoredToken, Timestamp, TokenId, TokenStore, TokenStoreError, UsedCode,
};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Counts the calls of two stores, and fails the one numbered `stop`.
struct Stop {
    calls: AtomicUsize,
    stop: usize,
}

impl Stop {
    fn new(stop: usize) -> Self {
        Self {
            calls: AtomicUsize::new(0),
            stop,
        }
    }

    /// Whether this call fails.
    fn fails(&self) -> bool {
        self.calls.fetch_add(1, Ordering::SeqCst) == self.stop
    }
}

struct Sessions<'a>(&'a MemorySessionStore, &'a Stop);
struct Tokens<'a>(&'a MemoryTokenStore, &'a Stop);

impl SessionStore for Sessions<'_> {
    async fn create(
        &self,
        session: NewSession,
        replacing: Option<Digest>,
        rule: &SessionRule,
        now: Timestamp,
    ) -> Result<Timestamp, SessionStoreError> {
        self.0.create(session, replacing, rule, now).await
    }

    async fn principal(
        &self,
        digest: &Digest,
        rule: &SessionRule,
        now: Timestamp,
    ) -> Result<Option<Principal>, SessionStoreError> {
        self.0.principal(digest, rule, now).await
    }

    async fn expiry(
        &self,
        digest: &Digest,
        now: Timestamp,
    ) -> Result<Option<Timestamp>, SessionStoreError> {
        self.0.expiry(digest, now).await
    }

    async fn holds(&self, person: &PrincipalId, now: Timestamp) -> Result<bool, SessionStoreError> {
        self.0.holds(person, now).await
    }

    async fn remove(&self, digest: &Digest) -> Result<(), SessionStoreError> {
        if self.1.fails() {
            return Err(SessionStoreError::Unavailable);
        }
        self.0.remove(digest).await
    }

    async fn remove_all_of(&self, person: &PrincipalId) -> Result<(), SessionStoreError> {
        self.0.remove_all_of(person).await
    }

    async fn sessions_of(&self, person: &Person) -> Result<Vec<Digest>, SessionStoreError> {
        if self.1.fails() {
            return Err(SessionStoreError::Unavailable);
        }
        self.0.sessions_of(person).await
    }
}

impl TokenStore for Tokens<'_> {
    async fn issue_code(
        &self,
        code: LoginCode,
        session: Option<Digest>,
    ) -> Result<(), TokenStoreError> {
        self.0.issue_code(code, session).await
    }

    async fn use_code(
        &self,
        digest: &Digest,
        now: Timestamp,
    ) -> Result<(UsedCode, SpentCode), TokenStoreError> {
        self.0.use_code(digest, now).await
    }

    async fn create(
        &self,
        token: NewToken,
        spent: &SpentCode,
    ) -> Result<Option<TokenId>, TokenStoreError> {
        self.0.create(token, spent).await
    }

    async fn get(&self, id: &TokenId) -> Result<StoredToken, TokenStoreError> {
        self.0.get(id).await
    }

    async fn revoke(
        &self,
        id: &TokenId,
        owner: &Person,
        at: Timestamp,
    ) -> Result<(), TokenStoreError> {
        if self.1.fails() {
            return Err(TokenStoreError::Unavailable);
        }
        self.0.revoke(id, owner, at).await
    }

    async fn active_of(&self, owner: &Person) -> Result<Vec<TokenId>, TokenStoreError> {
        if self.1.fails() {
            return Err(TokenStoreError::Unavailable);
        }
        self.0.active_of(owner).await
    }

    async fn codes_of(&self, owner: &Person) -> Result<Vec<Digest>, TokenStoreError> {
        if self.1.fails() {
            return Err(TokenStoreError::Unavailable);
        }
        self.0.codes_of(owner).await
    }

    async fn remove_code(&self, digest: &Digest) -> Result<(), TokenStoreError> {
        if self.1.fails() {
            return Err(TokenStoreError::Unavailable);
        }
        self.0.remove_code(digest).await
    }
}

/// The sessions, codes and unrevoked tokens of ana that are left.
fn left(sessions: &MemorySessionStore, tokens: &MemoryTokenStore, ids: &[TokenId]) -> [usize; 3] {
    let ana = person("ana");
    [
        block_on(sessions.sessions_of(&ana)).unwrap().len(),
        block_on(tokens.codes_of(&ana)).unwrap().len(),
        ids.iter().filter(|id| unrevoked(tokens, id)).count(),
    ]
}

#[test]
fn a_rerun_after_a_stop_at_each_call_finishes_the_work_and_counts_only_what_it_changed() {
    let ana = || {
        let (sessions, tokens) = stores();
        sign_in(&sessions, "ana", 1, 2);
        code_for(&tokens, "ana", 30, 1);
        let ids = tokens_for(&tokens, "ana", 1, &["studio", "laptop"]);
        (sessions, tokens, ids)
    };
    let counted = Stop::new(usize::MAX);
    let (sessions, tokens, _) = ana();
    block_on(sign_out(
        &Sessions(&sessions, &counted),
        &Tokens(&tokens, &counted),
        &person("ana"),
        &Stepped::new(|| {}),
    ))
    .unwrap();
    let calls = counted.calls.load(Ordering::SeqCst);
    assert!(calls >= 9, "a full run makes {calls} calls");
    for stop in 0..calls {
        let (sessions, tokens, ids) = ana();
        let stopping = Stop::new(stop);

        let stopped = block_on(sign_out(
            &Sessions(&sessions, &stopping),
            &Tokens(&tokens, &stopping),
            &person("ana"),
            &Stepped::new(|| {}),
        ));

        assert!(stopped.is_err(), "the run that stops at call {stop}");
        let [sessions_left, _, tokens_left] = left(&sessions, &tokens, &ids);
        let rerun = block_on(sign_out(
            &*sessions,
            &tokens,
            &person("ana"),
            &Stepped::new(|| {}),
        ))
        .unwrap();
        assert_eq!(
            (rerun.sessions_ended(), rerun.tokens_revoked()),
            (sessions_left, tokens_left),
            "the rerun after a stop at call {stop}"
        );
        assert_eq!(
            left(&sessions, &tokens, &ids),
            [0, 0, 0],
            "after call {stop}"
        );
        let third = block_on(sign_out(
            &*sessions,
            &tokens,
            &person("ana"),
            &Stepped::new(|| {}),
        ))
        .unwrap();
        assert_eq!((third.sessions_ended(), third.tokens_revoked()), (0, 0));
    }
}

#[test]
fn a_sign_out_that_stops_while_it_revokes_reports_what_it_ended_and_the_sign_in_during_the_wait() {
    let run = |stopping: &Stop| {
        let (sessions, tokens) = stores();
        sign_in(&sessions, "ana", 1, 1);
        tokens_for(&tokens, "ana", 1, &["studio", "laptop"]);
        let clock = Stepped::new(|| sign_in(&sessions, "ana", 2, 1));
        block_on(sign_out(
            &Sessions(&sessions, stopping),
            &Tokens(&tokens, stopping),
            &person("ana"),
            &clock,
        ))
    };
    let counted = Stop::new(usize::MAX);
    run(&counted).unwrap();
    // The last call of a full run revokes the second token.
    let stopping = Stop::new(counted.calls.load(Ordering::SeqCst) - 1);

    let stopped = run(&stopping).unwrap_err();

    assert!(
        matches!(stopped, SignOutError::Tokens { .. }),
        "{stopped:?}"
    );
    let done = stopped.done();
    assert_eq!(done.sessions_ended(), 2);
    assert!(done.signed_in_during(), "the sign-in during the wait");
    assert_eq!(done.tokens_revoked(), 1);
}

#[test]
fn a_sign_out_that_stops_after_the_wait_reports_the_sessions_it_ended_before_it() {
    let (sessions, tokens) = stores();
    sign_in(&sessions, "ana", 1, 2);
    // Calls 0 to 2 read and end the two sessions; call 3, the read after
    // the wait, fails.
    let stopping = Stop::new(3);

    let stopped = block_on(sign_out(
        &Sessions(&sessions, &stopping),
        &Tokens(&tokens, &stopping),
        &person("ana"),
        &Stepped::new(|| {}),
    ))
    .unwrap_err();

    assert!(
        matches!(stopped, SignOutError::Sessions { .. }),
        "{stopped:?}"
    );
    let done = stopped.done();
    assert_eq!(
        (
            done.sessions_ended(),
            done.signed_in_during(),
            done.tokens_revoked()
        ),
        (2, false, 0)
    );
}
