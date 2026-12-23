use super::{SIGN_OUT_WAIT, SignOutClock, sign_out};
use crate::contract::block_on;
use crate::memory::{MemorySessionStore, MemoryTokenStore};
use crate::session::{NewSession, SessionRule};
use crate::{
    CODE_LIFE, Digest, Email, LoginCode, NewToken, Person, Principal, PrincipalId, SESSION_IDLE,
    SessionStore as _, Timestamp, TokenId, TokenLabel, TokenStore as _, TokenStoreError,
};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// The time the tests start at.
const START: u64 = 1_000_000;

/// A clock that stands still until the sign-out waits, and then moves on by
/// the wait. It records what the stores held when the wait began.
struct Stepped<'a> {
    now: AtomicU64,
    waited: AtomicU64,
    on_wait: Box<dyn Fn() + Send + Sync + 'a>,
}

impl<'a> Stepped<'a> {
    fn new(on_wait: impl Fn() + Send + Sync + 'a) -> Self {
        Self {
            now: AtomicU64::new(START),
            waited: AtomicU64::new(0),
            on_wait: Box::new(on_wait),
        }
    }

    fn at(&self) -> Timestamp {
        Timestamp::from_secs(self.now.load(Ordering::SeqCst))
    }
}

impl SignOutClock for Stepped<'_> {
    fn now(&self) -> Timestamp {
        self.at()
    }

    async fn wait(&self, seconds: u64) {
        (self.on_wait)();
        self.waited.fetch_add(seconds, Ordering::SeqCst);
        self.now.fetch_add(seconds, Ordering::SeqCst);
    }
}

fn email(name: &str) -> Email {
    Email::try_from(format!("{name}@example.com").as_str()).unwrap()
}

fn person(name: &str) -> Person {
    email(name).into()
}

fn rule() -> SessionRule {
    SessionRule::new(SESSION_IDLE)
}

/// Signs `name` in `count` times, each session marked from `mark` on.
fn sign_in(sessions: &MemorySessionStore, name: &str, mark: u8, count: u8) {
    for tag in mark..mark + count {
        let principal = Principal::with_email(email(name).principal_id(), email(name));
        let session = NewSession::new(Digest::from_bytes([tag; 32]), principal);
        block_on(sessions.create(session, None, &rule(), Timestamp::from_secs(START))).unwrap();
    }
}

/// Gives `name` a token for each of `labels`, each marked from `mark` on.
fn tokens_for(tokens: &MemoryTokenStore, name: &str, mark: u8, labels: &[&str]) -> Vec<TokenId> {
    let mut ids = Vec::new();
    for (tag, label) in (mark..).zip(labels) {
        let id = TokenId::from_random([tag; 16]);
        let token = NewToken::new(
            id.clone(),
            Digest::from_bytes([tag; 32]),
            person(name),
            TokenLabel::try_from(*label).unwrap(),
            Timestamp::from_secs(START - 100),
        );
        block_on(tokens.create(token)).unwrap();
        ids.push(id);
    }
    ids
}

fn live(sessions: &MemorySessionStore, tag: u8, now: Timestamp) -> bool {
    let digest = Digest::from_bytes([tag; 32]);
    block_on(sessions.principal(&digest, &rule(), now))
        .unwrap()
        .is_some()
}

fn active(tokens: &MemoryTokenStore, id: &TokenId, now: Timestamp) -> bool {
    block_on(tokens.get(id)).unwrap().is_active(now)
}

#[test]
fn a_sign_out_ends_every_session_and_revokes_every_active_token_of_the_person_and_leaves_another_persons()
 {
    let (sessions, tokens) = (MemorySessionStore::new(), MemoryTokenStore::new());
    sign_in(&sessions, "ana", 1, 3);
    sign_in(&sessions, "jo", 10, 1);
    let ana = tokens_for(&tokens, "ana", 1, &["studio", "laptop"]);
    let jo = tokens_for(&tokens, "jo", 10, &["studio"]);
    let clock = Stepped::new(|| {});
    let id = email("ana").principal_id();

    let done = block_on(sign_out(
        &sessions,
        &tokens,
        &person("ana"),
        Some(&id),
        &clock,
    ))
    .unwrap();

    assert_eq!((done.sessions_ended(), done.tokens_revoked()), (3, 2));
    let now = clock.at();
    assert!(
        (1..=3).all(|tag| !live(&sessions, tag, now)),
        "ana's sessions"
    );
    assert!(
        ana.iter().all(|id| !active(&tokens, id, now)),
        "ana's tokens"
    );
    assert!(live(&sessions, 10, now), "jo's session");
    assert!(active(&tokens, &jo[0], now), "jo's token");
}

#[test]
fn a_sign_out_ends_the_sessions_before_it_waits_and_revokes_the_tokens_after() {
    let (sessions, tokens) = (MemorySessionStore::new(), MemoryTokenStore::new());
    sign_in(&sessions, "ana", 1, 1);
    let ana = tokens_for(&tokens, "ana", 1, &["studio"]);
    let seen = OnceLock::new();
    let clock = Stepped::new(|| {
        let at = Timestamp::from_secs(START);
        seen.set((live(&sessions, 1, at), active(&tokens, &ana[0], at)))
            .unwrap();
    });
    let id = email("ana").principal_id();

    block_on(sign_out(
        &sessions,
        &tokens,
        &person("ana"),
        Some(&id),
        &clock,
    ))
    .unwrap();

    assert_eq!(
        seen.get(),
        Some(&(false, true)),
        "(session, token) at the wait"
    );
    assert_eq!(clock.waited.load(Ordering::SeqCst), CODE_LIFE + 1);
    assert_eq!(SIGN_OUT_WAIT, CODE_LIFE + 1);
    let revoked = block_on(tokens.get(&ana[0])).unwrap().revoked();
    assert_eq!(revoked, Some(Timestamp::from_secs(START + SIGN_OUT_WAIT)));
}

#[test]
fn a_login_code_issued_before_a_sign_out_cannot_be_used_after_it() {
    let (sessions, tokens) = (MemorySessionStore::new(), MemoryTokenStore::new());
    sign_in(&sessions, "ana", 1, 1);
    let code = LoginCode::new(
        Digest::from_bytes([40; 32]),
        person("ana"),
        4000,
        Timestamp::from_secs(START),
    );
    block_on(tokens.issue_code(code.clone())).unwrap();
    let clock = Stepped::new(|| {});
    let id = email("ana").principal_id();

    block_on(sign_out(
        &sessions,
        &tokens,
        &person("ana"),
        Some(&id),
        &clock,
    ))
    .unwrap();

    let used = block_on(tokens.use_code(code.digest(), clock.at()));
    assert_eq!(used, Err(TokenStoreError::CodeRefused));
}

#[test]
fn a_login_code_issued_without_a_sign_out_is_used_at_the_same_moment() {
    let tokens = MemoryTokenStore::new();
    let code = LoginCode::new(
        Digest::from_bytes([41; 32]),
        person("ana"),
        4000,
        Timestamp::from_secs(START),
    );
    block_on(tokens.issue_code(code.clone())).unwrap();
    let moment = Timestamp::from_secs(START + CODE_LIFE - 1);
    assert!(block_on(tokens.use_code(code.digest(), moment)).is_ok());
}

#[test]
fn a_second_sign_out_counts_no_sessions_and_no_tokens() {
    let (sessions, tokens) = (MemorySessionStore::new(), MemoryTokenStore::new());
    sign_in(&sessions, "ana", 1, 2);
    tokens_for(&tokens, "ana", 1, &["studio"]);
    let id = email("ana").principal_id();
    let first = Stepped::new(|| {});
    block_on(sign_out(
        &sessions,
        &tokens,
        &person("ana"),
        Some(&id),
        &first,
    ))
    .unwrap();
    let second = Stepped::new(|| {});

    let again = block_on(sign_out(
        &sessions,
        &tokens,
        &person("ana"),
        Some(&id),
        &second,
    ))
    .unwrap();

    assert_eq!((again.sessions_ended(), again.tokens_revoked()), (0, 0));
}

#[test]
fn a_sign_out_with_no_session_id_ends_no_session_and_still_revokes_the_tokens() {
    let (sessions, tokens) = (MemorySessionStore::new(), MemoryTokenStore::new());
    sign_in(&sessions, "ana", 1, 1);
    let ana = tokens_for(&tokens, "ana", 1, &["studio"]);
    let clock = Stepped::new(|| {});

    let done = block_on(sign_out(&sessions, &tokens, &person("ana"), None, &clock)).unwrap();

    assert_eq!((done.sessions_ended(), done.tokens_revoked()), (0, 1));
    assert!(live(&sessions, 1, clock.at()), "the session is kept");
    assert!(
        !active(&tokens, &ana[0], clock.at()),
        "the token is revoked"
    );
}

#[test]
fn a_sign_out_ends_the_sessions_kept_under_a_principal_other_than_the_address() {
    let (sessions, tokens) = (MemorySessionStore::new(), MemoryTokenStore::new());
    let listed = PrincipalId::try_from("ana-entry").unwrap();
    let principal = Principal::with_email(listed.clone(), email("ana"));
    let session = NewSession::new(Digest::from_bytes([7; 32]), principal);
    block_on(sessions.create(session, None, &rule(), Timestamp::from_secs(START))).unwrap();
    let clock = Stepped::new(|| {});

    let done = block_on(sign_out(
        &sessions,
        &tokens,
        &person("ana"),
        Some(&listed),
        &clock,
    ))
    .unwrap();

    assert_eq!(done.sessions_ended(), 1);
    assert!(!live(&sessions, 7, clock.at()));
}
