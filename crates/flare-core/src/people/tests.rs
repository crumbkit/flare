use super::{SIGN_OUT_WAIT, SignOutClock, sign_out};
use crate::contract::block_on;
use crate::contract::token_store::minted;
use crate::memory::{MemorySessionStore, MemoryTokenStore};
use crate::session::{NewSession, SessionRule};
use crate::{
    CODE_LIFE, Digest, Email, LoginCode, NewToken, Person, Principal, PrincipalId, SESSION_IDLE,
    SessionStore as _, TOKEN_LIFE, Timestamp, TokenId, TokenLabel, TokenStore as _,
    TokenStoreError,
};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

mod stops;

/// The time the tests start at.
const START: u64 = 1_000_000;

/// A clock that stands still until the sign-out waits, and then moves on by
/// the wait. It runs `on_wait` when the wait begins.
struct Stepped<'a> {
    now: AtomicU64,
    waited: AtomicU64,
    on_wait: Box<dyn Fn() + Send + Sync + 'a>,
}

impl<'a> Stepped<'a> {
    fn new(on_wait: impl Fn() + Send + Sync + 'a) -> Self {
        Self::from(START, on_wait)
    }

    fn from(start: u64, on_wait: impl Fn() + Send + Sync + 'a) -> Self {
        Self {
            now: AtomicU64::new(start),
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

/// A session store and a token store that checks a code's session in it.
fn stores() -> (Arc<MemorySessionStore>, MemoryTokenStore) {
    let sessions = Arc::new(MemorySessionStore::new());
    let tokens = MemoryTokenStore::fenced_by(Arc::clone(&sessions));
    (sessions, tokens)
}

/// Creates the session `tag` of `principal`.
fn session_of(sessions: &MemorySessionStore, principal: Principal, tag: u8) {
    let session = NewSession::new(Digest::from_bytes([tag; 32]), principal);
    block_on(sessions.create(session, None, &rule(), Timestamp::from_secs(START))).unwrap();
}

/// Signs `name` in `count` times, each session marked from `mark` on.
fn sign_in(sessions: &MemorySessionStore, name: &str, mark: u8, count: u8) {
    for tag in mark..mark + count {
        let principal = Principal::with_email(email(name).principal_id(), email(name));
        session_of(sessions, principal, tag);
    }
}

/// A token of `name` with `label`, marked `tag`, created at `created`.
fn token(name: &str, tag: u8, label: &str, created: u64) -> NewToken {
    NewToken::new(
        TokenId::from_random([tag; 16]),
        Digest::from_bytes([tag; 32]),
        person(name),
        TokenLabel::try_from(label).unwrap(),
        Timestamp::from_secs(created),
    )
}

/// Gives `name` a token for each of `labels`, each marked from `mark` on.
fn tokens_for(tokens: &MemoryTokenStore, name: &str, mark: u8, labels: &[&str]) -> Vec<TokenId> {
    let mut ids = Vec::new();
    for (tag, label) in (mark..).zip(labels) {
        let made = token(name, tag, label, START - 100);
        ids.push(made.id().clone());
        block_on(minted(tokens, made)).unwrap();
    }
    ids
}

/// Issues the login code `tag` of `name` at `START` from the session
/// `session`.
fn code_for(tokens: &MemoryTokenStore, name: &str, tag: u8, session: u8) -> LoginCode {
    let code = LoginCode::new(
        Digest::from_bytes([tag; 32]),
        person(name),
        4000,
        Timestamp::from_secs(START),
    );
    let fence = Some(Digest::from_bytes([session; 32]));
    block_on(tokens.issue_code(code.clone(), fence)).unwrap();
    code
}

fn live(sessions: &MemorySessionStore, tag: u8, now: Timestamp) -> bool {
    let digest = Digest::from_bytes([tag; 32]);
    block_on(sessions.principal(&digest, &rule(), now))
        .unwrap()
        .is_some()
}

fn unrevoked(tokens: &MemoryTokenStore, id: &TokenId) -> bool {
    block_on(tokens.get(id)).unwrap().revoked().is_none()
}

#[test]
fn a_sign_out_ends_every_session_and_revokes_every_token_of_the_person_and_leaves_another_persons()
{
    let (sessions, tokens) = stores();
    sign_in(&sessions, "ana", 1, 3);
    sign_in(&sessions, "jo", 10, 1);
    let ana = tokens_for(&tokens, "ana", 1, &["studio", "laptop"]);
    let jo = tokens_for(&tokens, "jo", 10, &["studio"]);
    let clock = Stepped::new(|| {});

    let done = block_on(sign_out(&*sessions, &tokens, &person("ana"), &clock)).unwrap();

    assert_eq!((done.sessions_ended(), done.tokens_revoked()), (3, 2));
    assert!(!done.signed_in_during(), "no sign-in during the wait");
    let now = clock.at();
    assert!(
        (1..=3).all(|tag| !live(&sessions, tag, now)),
        "ana's sessions"
    );
    assert!(ana.iter().all(|id| !unrevoked(&tokens, id)), "ana's tokens");
    assert!(live(&sessions, 10, now), "jo's session");
    assert!(unrevoked(&tokens, &jo[0]), "jo's token");
}

#[test]
fn a_sign_out_ends_the_sessions_before_it_waits_and_revokes_the_tokens_after() {
    let (sessions, tokens) = stores();
    sign_in(&sessions, "ana", 1, 1);
    let ana = tokens_for(&tokens, "ana", 1, &["studio"]);
    let seen = OnceLock::new();
    let clock = Stepped::new(|| {
        let at = Timestamp::from_secs(START);
        seen.set((live(&sessions, 1, at), unrevoked(&tokens, &ana[0])))
            .unwrap();
    });

    block_on(sign_out(&*sessions, &tokens, &person("ana"), &clock)).unwrap();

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
fn a_session_kept_under_an_id_the_rule_no_longer_gives_is_ended_and_another_persons_under_that_id_is_not()
 {
    let (sessions, tokens) = stores();
    let entry = PrincipalId::try_from("ana-entry").unwrap();
    session_of(
        &sessions,
        Principal::with_email(entry.clone(), email("ana")),
        7,
    );
    session_of(&sessions, Principal::with_email(entry, email("bo")), 8);
    let clock = Stepped::new(|| {});

    let done = block_on(sign_out(&*sessions, &tokens, &person("ana"), &clock)).unwrap();

    assert_eq!(done.sessions_ended(), 1);
    assert!(!live(&sessions, 7, clock.at()), "ana's session");
    assert!(
        live(&sessions, 8, clock.at()),
        "bo's session under the same id"
    );
}

#[test]
fn a_session_of_a_person_named_by_username_is_found_by_the_username() {
    let (sessions, tokens) = stores();
    let ada = Person::try_from("ada").unwrap();
    let kept = Principal::with_person(email("ada").principal_id(), ada.clone(), Some(email("ada")));
    session_of(&sessions, kept, 9);
    let clock = Stepped::new(|| {});

    let done = block_on(sign_out(&*sessions, &tokens, &ada, &clock)).unwrap();

    assert_eq!(done.sessions_ended(), 1);
    assert!(!live(&sessions, 9, clock.at()));
}

#[test]
fn a_token_that_expires_within_the_operators_clock_error_is_revoked() {
    let (sessions, tokens) = stores();
    // The token expires at START + TOKEN_LIFE. The site's time is 1,000
    // seconds before that, and the operator's clock runs an hour ahead of
    // the site, so the operator reads the token as expired.
    let made = token("ana", 3, "studio", START);
    let id = made.id().clone();
    block_on(minted(&tokens, made)).unwrap();
    let clock = Stepped::from(START + TOKEN_LIFE - 1000 + 3600, || {});

    let done = block_on(sign_out(&*sessions, &tokens, &person("ana"), &clock)).unwrap();

    assert_eq!(done.tokens_revoked(), 1);
    assert!(!unrevoked(&tokens, &id));
}

#[test]
fn a_session_created_during_the_wait_is_ended_after_it_and_the_sign_out_says_so() {
    let (sessions, tokens) = stores();
    sign_in(&sessions, "ana", 1, 1);
    let clock = Stepped::new(|| sign_in(&sessions, "ana", 2, 1));

    let done = block_on(sign_out(&*sessions, &tokens, &person("ana"), &clock)).unwrap();

    assert_eq!(done.sessions_ended(), 2);
    assert!(done.signed_in_during(), "the sign-in during the wait");
    assert!(!live(&sessions, 2, clock.at()), "the new session");
}

#[test]
fn a_code_issued_before_the_sign_out_is_deleted_whether_or_not_it_was_spent() {
    let (sessions, tokens) = stores();
    sign_in(&sessions, "ana", 1, 1);
    let unspent = code_for(&tokens, "ana", 40, 1);
    let spent = code_for(&tokens, "ana", 41, 1);
    let theirs = LoginCode::new(
        Digest::from_bytes([42; 32]),
        person("jo"),
        4000,
        Timestamp::from_secs(START),
    );
    block_on(tokens.issue_code(theirs.clone(), None)).unwrap();
    let (_, spend) =
        block_on(tokens.use_code(spent.digest(), Timestamp::from_secs(START))).unwrap();
    let clock = Stepped::new(|| {});

    block_on(sign_out(&*sessions, &tokens, &person("ana"), &clock)).unwrap();

    let early = Timestamp::from_secs(START + 1);
    let used = block_on(tokens.use_code(unspent.digest(), early));
    assert_eq!(used, Err(TokenStoreError::CodeRefused), "the unspent code");
    let late = token("ana", 43, "late", START + 1);
    let bought = block_on(tokens.create(late.clone(), &spend));
    assert_eq!(
        bought,
        Err(TokenStoreError::CodeRefused),
        "the spent code's token"
    );
    assert_eq!(
        block_on(tokens.get(late.id())),
        Err(TokenStoreError::NotFound)
    );
    let kept = block_on(tokens.codes_of(&person("jo"))).unwrap();
    assert_eq!(kept, vec![*theirs.digest()], "jo's code");
}

#[test]
fn a_session_that_the_sign_out_ended_issues_no_code() {
    let (sessions, tokens) = stores();
    sign_in(&sessions, "ana", 1, 1);
    let clock = Stepped::new(|| {});

    block_on(sign_out(&*sessions, &tokens, &person("ana"), &clock)).unwrap();

    let code = LoginCode::new(
        Digest::from_bytes([44; 32]),
        person("ana"),
        4000,
        clock.at(),
    );
    let fence = Some(Digest::from_bytes([1; 32]));
    let issued = block_on(tokens.issue_code(code, fence));
    assert_eq!(issued, Err(TokenStoreError::SessionEnded));
}

#[test]
fn a_second_sign_out_counts_no_sessions_and_no_tokens() {
    let (sessions, tokens) = stores();
    sign_in(&sessions, "ana", 1, 2);
    tokens_for(&tokens, "ana", 1, &["studio"]);
    block_on(sign_out(
        &*sessions,
        &tokens,
        &person("ana"),
        &Stepped::new(|| {}),
    ))
    .unwrap();

    let again = block_on(sign_out(
        &*sessions,
        &tokens,
        &person("ana"),
        &Stepped::new(|| {}),
    ))
    .unwrap();

    assert_eq!((again.sessions_ended(), again.tokens_revoked()), (0, 0));
}
