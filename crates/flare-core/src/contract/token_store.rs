//! The [`TokenStore`] contract suite. Every function writes the codes and
//! tokens it needs, so the caller passes a new, empty store.

use super::{Clause, People, RunTogether, Violation, ensure, fixture, unexpected};
use crate::{
    Digest, Email, LoginCode, MailDomain, NewSession, NewToken, Person, SessionRule, SessionStore,
    SpendMark, SpentCode, TOKEN_LIFE, Timestamp, TokenId, TokenLabel, TokenStore, TokenStoreError,
};

/// The owners and labels that the suite uses. Every code, and every token
/// of the owner, was made under the `domain` rule of example.com, so each
/// clause that reads one back checks that the store keeps that domain. The
/// other owner's tokens were made under no `domain` rule.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct TokenFixture {
    owner: Person,
    domain: MailDomain,
    other_owner: Person,
    label: TokenLabel,
    other_label: TokenLabel,
}

impl TokenFixture {
    /// The standard fixture.
    ///
    /// # Errors
    ///
    /// Returns a [`Violation`] if a constant of the fixture is refused by its
    /// type, which means this crate is broken.
    pub fn standard() -> Result<Self, Violation> {
        Self::of(People::Emails)
    }

    /// The fixture with `people` as its owners. A username owner's codes
    /// and tokens keep a verified address beside the username.
    ///
    /// # Errors
    ///
    /// Returns a [`Violation`] if a constant of the fixture is refused by its
    /// type, which means this crate is broken.
    pub fn of(people: People) -> Result<Self, Violation> {
        Ok(Self {
            owner: people.person("owner")?,
            domain: fixture(MailDomain::try_from("example.com"))?,
            other_owner: people.person("other")?,
            label: fixture(TokenLabel::try_from("flare on studio"))?,
            other_label: fixture(TokenLabel::try_from("flare on laptop"))?,
        })
    }

    /// The address kept beside a username owner: the username at
    /// example.com.
    fn email_of(owner: &Person) -> Option<Email> {
        match owner {
            Person::Email(_) => None,
            Person::Username(name) => {
                Email::try_from(format!("{}@example.com", name.as_str()).as_str()).ok()
            }
        }
    }

    fn code(&self, tag: u8, issued: u64) -> LoginCode {
        LoginCode::new(
            Digest::from_bytes([tag; 32]),
            self.owner.clone(),
            4000 + u16::from(tag),
            Timestamp::from_secs(issued),
        )
        .with_email(Self::email_of(&self.owner))
        .with_admit_domain(Some(self.domain.clone()))
    }

    fn token(&self, tag: u8, owner: &Person, label: &TokenLabel, created: u64) -> NewToken {
        NewToken::new(
            TokenId::from_random([tag; 16]),
            Digest::from_bytes([tag; 32]),
            owner.clone(),
            label.clone(),
            Timestamp::from_secs(created),
        )
        .with_email(Self::email_of(owner))
        .with_admit_domain((*owner == self.owner).then(|| self.domain.clone()))
    }
}

fn at(seconds: u64) -> Timestamp {
    Timestamp::from_secs(seconds)
}

/// Issues a login code of `owner` with `digest` at `issued`, and spends
/// it at the same time.
///
/// # Errors
///
/// Returns the store's error.
pub async fn spent_code<T: TokenStore>(
    store: &T,
    owner: &Person,
    digest: Digest,
    issued: u64,
) -> Result<SpentCode, TokenStoreError> {
    let code = LoginCode::new(digest, owner.clone(), 4000, at(issued));
    store.issue_code(code, None).await?;
    let (_, spent) = store.use_code(&digest, at(issued)).await?;
    Ok(spent)
}

/// Creates `token` with a login code of its own, which [`spent_code`]
/// issues and spends at the token's creation time. The code's digest is
/// the 32 bytes of the token id's text, so each token id gives its own
/// code, and none is a digest whose bytes are all one value, as the
/// clauses' own codes are.
///
/// # Errors
///
/// Returns the store's error.
pub async fn minted<T: TokenStore>(
    store: &T,
    token: NewToken,
) -> Result<Option<TokenId>, TokenStoreError> {
    let mut bytes = [0_u8; 32];
    for (byte, text) in bytes.iter_mut().zip(token.id().as_str().bytes()) {
        *byte = text;
    }
    let spent = spent_code(
        store,
        token.owner(),
        Digest::from_bytes(bytes),
        token.created().as_secs(),
    )
    .await?;
    store.create(token, &spent).await
}

/// A login code gives its owner and port once, and a second use is refused.
///
/// # Errors
///
/// Returns [`Clause::ACodeIsUsedOnce`] otherwise.
pub async fn a_code_is_used_once<T: TokenStore>(
    store: &T,
    contract_fixture: &TokenFixture,
) -> Result<(), Violation> {
    let code = contract_fixture.code(1, 100);
    unexpected(store.issue_code(code.clone(), None).await)?;
    let first = store.use_code(code.digest(), at(110)).await;
    ensure(
        first.as_ref().is_ok_and(|(used, _)| *used == code.used()),
        Clause::ACodeIsUsedOnce,
        || format!("first use answered {first:?}"),
    )?;
    let second = store.use_code(code.digest(), at(111)).await;
    ensure(
        second == Err(TokenStoreError::CodeRefused),
        Clause::ACodeIsUsedOnce,
        || format!("second use answered {second:?}"),
    )
}

/// A code used before its expiry works, and one used at or after its
/// expiry is refused.
///
/// # Errors
///
/// Returns [`Clause::AnExpiredCodeIsRefused`] otherwise.
pub async fn an_expired_code_is_refused<T: TokenStore>(
    store: &T,
    contract_fixture: &TokenFixture,
) -> Result<(), Violation> {
    let late = contract_fixture.code(2, 100);
    let timely = contract_fixture.code(3, 100);
    unexpected(store.issue_code(late.clone(), None).await)?;
    unexpected(store.issue_code(timely.clone(), None).await)?;
    let refused = store.use_code(late.digest(), late.expires()).await;
    let used = store
        .use_code(timely.digest(), at(late.expires().as_secs() - 1))
        .await;
    ensure(
        refused == Err(TokenStoreError::CodeRefused) && used.is_ok(),
        Clause::AnExpiredCodeIsRefused,
        || format!("expired use {refused:?}, timely use {used:?}"),
    )
}

/// A code that was never issued is refused.
///
/// # Errors
///
/// Returns [`Clause::AnUnknownCodeIsRefused`] otherwise.
pub async fn an_unknown_code_is_refused<T: TokenStore>(
    store: &T,
    _contract_fixture: &TokenFixture,
) -> Result<(), Violation> {
    let answer = store.use_code(&Digest::from_bytes([9; 32]), at(1)).await;
    ensure(
        answer == Err(TokenStoreError::CodeRefused),
        Clause::AnUnknownCodeIsRefused,
        || format!("{answer:?}"),
    )
}

/// Two uses of one code that run together give one success and one
/// refusal.
///
/// # Errors
///
/// Returns [`Clause::ConcurrentUsesOfOneCodeGiveOneSuccess`] otherwise.
pub async fn concurrent_uses_of_one_code_give_one_success<T: TokenStore>(
    store: &T,
    contract_fixture: &TokenFixture,
    runner: &impl RunTogether,
) -> Result<(), Violation> {
    for round in 0..8_u8 {
        let code = contract_fixture.code(round.saturating_add(10), 100);
        unexpected(store.issue_code(code.clone(), None).await)?;
        let answers = runner
            .run_together(
                || store.use_code(code.digest(), at(101)),
                || store.use_code(code.digest(), at(101)),
            )
            .await;
        let (one, two) = unexpected(answers.ok_or("a concurrent use panicked"))?;
        let refused = Err(TokenStoreError::CodeRefused);
        ensure(
            (one.is_ok() && two == refused) || (one == refused && two.is_ok()),
            Clause::ConcurrentUsesOfOneCodeGiveOneSuccess,
            || format!("round {round}: {one:?} and {two:?}"),
        )?;
    }
    Ok(())
}

/// A created token reads back with its owner, label, digest, creation
/// time, a 90-day expiry and no revoked time.
///
/// # Errors
///
/// Returns [`Clause::ATokenReadsBack`] otherwise.
pub async fn a_token_reads_back<T: TokenStore>(
    store: &T,
    contract_fixture: &TokenFixture,
) -> Result<(), Violation> {
    let token = contract_fixture.token(1, &contract_fixture.owner, &contract_fixture.label, 50);
    let revoked = unexpected(minted(store, token.clone()).await)?;
    let read = unexpected(store.get(token.id()).await)?;
    ensure(
        revoked.is_none()
            && read == token.clone().stored()
            && read.expires().as_secs() == 50 + TOKEN_LIFE,
        Clause::ATokenReadsBack,
        || format!("revoked {revoked:?}, read {read:?}"),
    )?;
    let spent = unexpected(
        spent_code(
            store,
            &contract_fixture.owner,
            Digest::from_bytes([0xA1; 32]),
            50,
        )
        .await,
    )?;
    let taken = store.create(token, &spent).await;
    ensure(
        taken == Err(TokenStoreError::Taken),
        Clause::ATokenReadsBack,
        || format!("a second create of one id answered {taken:?}"),
    )
}

/// An unknown token id answers not found.
///
/// # Errors
///
/// Returns [`Clause::AnUnknownTokenIsNotFound`] otherwise.
pub async fn an_unknown_token_is_not_found<T: TokenStore>(
    store: &T,
    _contract_fixture: &TokenFixture,
) -> Result<(), Violation> {
    let answer = store.get(&TokenId::from_random([7; 16])).await;
    ensure(
        answer == Err(TokenStoreError::NotFound),
        Clause::AnUnknownTokenIsNotFound,
        || format!("{answer:?}"),
    )
}

/// A revoke sets the revoked time, and a second revoke keeps the first
/// time.
///
/// # Errors
///
/// Returns [`Clause::ARevokeKeepsItsFirstTime`] otherwise.
pub async fn a_revoke_keeps_its_first_time<T: TokenStore>(
    store: &T,
    contract_fixture: &TokenFixture,
) -> Result<(), Violation> {
    let owner = &contract_fixture.owner;
    let token = contract_fixture.token(2, owner, &contract_fixture.label, 50);
    unexpected(minted(store, token.clone()).await)?;
    unexpected(store.revoke(token.id(), owner, at(60)).await)?;
    unexpected(store.revoke(token.id(), owner, at(70)).await)?;
    let read = unexpected(store.get(token.id()).await)?;
    ensure(
        read.revoked() == Some(at(60)),
        Clause::ARevokeKeepsItsFirstTime,
        || format!("{read:?}"),
    )
}

/// A revoke by someone other than the owner answers not found and changes
/// nothing, and the owner's revoke applies.
///
/// # Errors
///
/// Returns [`Clause::ARevokeByAnotherOwnerIsNotFound`] otherwise.
pub async fn a_revoke_by_another_owner_is_not_found<T: TokenStore>(
    store: &T,
    contract_fixture: &TokenFixture,
) -> Result<(), Violation> {
    let owner = &contract_fixture.owner;
    let token = contract_fixture.token(3, owner, &contract_fixture.label, 50);
    unexpected(minted(store, token.clone()).await)?;
    let refused = store
        .revoke(token.id(), &contract_fixture.other_owner, at(60))
        .await;
    let kept = unexpected(store.get(token.id()).await)?;
    ensure(
        refused == Err(TokenStoreError::NotFound) && kept.revoked().is_none(),
        Clause::ARevokeByAnotherOwnerIsNotFound,
        || format!("another owner's revoke {refused:?}, token {kept:?}"),
    )?;
    let applied = store.revoke(token.id(), owner, at(61)).await;
    let read = unexpected(store.get(token.id()).await)?;
    ensure(
        applied.is_ok() && read.revoked() == Some(at(61)),
        Clause::ARevokeByAnotherOwnerIsNotFound,
        || format!("the owner's revoke {applied:?}, token {read:?}"),
    )
}

/// A new token revokes the owner's active token with the same label, and
/// leaves other labels and other owners' tokens active.
///
/// # Errors
///
/// Returns [`Clause::ANewTokenWithTheSameLabelRevokesTheOld`] otherwise.
pub async fn a_new_token_with_the_same_label_revokes_the_old<T: TokenStore>(
    store: &T,
    contract_fixture: &TokenFixture,
) -> Result<(), Violation> {
    let (owner, other) = (&contract_fixture.owner, &contract_fixture.other_owner);
    let (label, other_label) = (&contract_fixture.label, &contract_fixture.other_label);
    let old = contract_fixture.token(4, owner, label, 50);
    let elsewhere = contract_fixture.token(5, owner, other_label, 51);
    let theirs = contract_fixture.token(6, other, label, 52);
    let new = contract_fixture.token(7, owner, label, 60);
    for token in [&old, &elsewhere, &theirs] {
        unexpected(minted(store, token.clone()).await)?;
    }
    let revoked = unexpected(minted(store, new.clone()).await)?;
    let old_read = unexpected(store.get(old.id()).await)?;
    let elsewhere_read = unexpected(store.get(elsewhere.id()).await)?;
    let theirs_read = unexpected(store.get(theirs.id()).await)?;
    let new_read = unexpected(store.get(new.id()).await)?;
    ensure(
        revoked.as_ref() == Some(old.id())
            && old_read.revoked() == Some(at(60))
            && elsewhere_read.revoked().is_none()
            && theirs_read.revoked().is_none()
            && new_read.revoked().is_none(),
        Clause::ANewTokenWithTheSameLabelRevokesTheOld,
        || {
            format!(
                "revoked {revoked:?}; old {old_read:?}, other label {elsewhere_read:?}, other owner {theirs_read:?}, new {new_read:?}"
            )
        },
    )
}

/// The unrevoked tokens of an owner are each token of that owner with no
/// revoked time, one per label, expired or not, and no revoked token and
/// no other owner's.
///
/// # Errors
///
/// Returns [`Clause::TheUnrevokedTokensOfAnOwnerAreNamed`] otherwise.
pub async fn the_unrevoked_tokens_of_an_owner_are_named<T: TokenStore>(
    store: &T,
    contract_fixture: &TokenFixture,
) -> Result<(), Violation> {
    let (owner, other) = (&contract_fixture.owner, &contract_fixture.other_owner);
    let (label, other_label) = (&contract_fixture.label, &contract_fixture.other_label);
    let third = fixture(TokenLabel::try_from("flare on desk"))?;
    let fourth = fixture(TokenLabel::try_from("flare on build host"))?;
    let expired = contract_fixture.token(20, owner, &fourth, 0);
    let replaced = contract_fixture.token(21, owner, label, 1000);
    let kept = contract_fixture.token(22, owner, other_label, 1001);
    let revoked = contract_fixture.token(23, owner, &third, 1002);
    let theirs = contract_fixture.token(24, other, label, 1003);
    let latest = contract_fixture.token(25, owner, label, 1004);
    for token in [&expired, &replaced, &kept, &revoked, &theirs, &latest] {
        unexpected(minted(store, token.clone()).await)?;
    }
    unexpected(store.revoke(revoked.id(), owner, at(1005)).await)?;
    let mut unrevoked = unexpected(store.active_of(owner).await)?;
    unrevoked.sort();
    let mut wanted = vec![expired.id().clone(), kept.id().clone(), latest.id().clone()];
    wanted.sort();
    ensure(
        unrevoked == wanted,
        Clause::TheUnrevokedTokensOfAnOwnerAreNamed,
        || format!("unrevoked {unrevoked:?}, wanted {wanted:?}"),
    )
}

/// The codes of an owner are each code of that owner, spent or not and
/// expired or not, and a removed code is gone, refused when used, and
/// removed again with no change.
///
/// # Errors
///
/// Returns [`Clause::TheCodesOfAnOwnerAreFoundAndRemoved`] otherwise.
pub async fn the_codes_of_an_owner_are_found_and_removed<T: TokenStore>(
    store: &T,
    contract_fixture: &TokenFixture,
) -> Result<(), Violation> {
    let spent = contract_fixture.code(30, 100);
    let expired = contract_fixture.code(31, 10);
    let fresh = contract_fixture.code(32, 100);
    let theirs = LoginCode::new(
        Digest::from_bytes([33; 32]),
        contract_fixture.other_owner.clone(),
        4033,
        at(100),
    );
    for code in [&spent, &expired, &fresh, &theirs] {
        unexpected(store.issue_code(code.clone(), None).await)?;
    }
    unexpected(store.use_code(spent.digest(), at(101)).await)?;
    let mut found = unexpected(store.codes_of(&contract_fixture.owner).await)?;
    found.sort();
    let mut wanted = vec![*spent.digest(), *expired.digest(), *fresh.digest()];
    wanted.sort();
    ensure(
        found == wanted,
        Clause::TheCodesOfAnOwnerAreFoundAndRemoved,
        || format!("found {found:?}, wanted {wanted:?}"),
    )?;
    unexpected(store.remove_code(fresh.digest()).await)?;
    unexpected(store.remove_code(fresh.digest()).await)?;
    let used = store.use_code(fresh.digest(), at(102)).await;
    let left = unexpected(store.codes_of(&contract_fixture.owner).await)?;
    let kept = unexpected(store.codes_of(&contract_fixture.other_owner).await)?;
    ensure(
        used == Err(TokenStoreError::CodeRefused)
            && left.len() == 2
            && !left.contains(fresh.digest())
            && kept == vec![*theirs.digest()],
        Clause::TheCodesOfAnOwnerAreFoundAndRemoved,
        || format!("use after the removal {used:?}, left {left:?}, the other owner's {kept:?}"),
    )
}

/// A token is written only while its code holds the mark of the use that
/// spent it, and a token of a removed code or of another use's mark is
/// refused as code refused and writes nothing.
///
/// # Errors
///
/// Returns [`Clause::ATokenNeedsTheMarkOfItsCode`] otherwise.
pub async fn a_token_needs_the_mark_of_its_code<T: TokenStore>(
    store: &T,
    contract_fixture: &TokenFixture,
) -> Result<(), Violation> {
    let owner = &contract_fixture.owner;
    let label = &contract_fixture.label;
    let removed = unexpected(spent_code(store, owner, Digest::from_bytes([40; 32]), 100).await)?;
    unexpected(store.remove_code(removed.digest()).await)?;
    let gone = contract_fixture.token(40, owner, label, 100);
    let after_removal = store.create(gone.clone(), &removed).await;
    let held = unexpected(spent_code(store, owner, Digest::from_bytes([41; 32]), 100).await)?;
    let forged = SpentCode::new(*held.digest(), SpendMark::new("another use"));
    let other = contract_fixture.token(41, owner, label, 100);
    let wrong_mark = store.create(other.clone(), &forged).await;
    let unwritten = (store.get(gone.id()).await, store.get(other.id()).await);
    let right = store.create(other.clone(), &held).await;
    ensure(
        after_removal == Err(TokenStoreError::CodeRefused)
            && wrong_mark == Err(TokenStoreError::CodeRefused)
            && unwritten
                == (
                    Err(TokenStoreError::NotFound),
                    Err(TokenStoreError::NotFound),
                )
            && right.is_ok(),
        Clause::ATokenNeedsTheMarkOfItsCode,
        || {
            format!(
                "removed code {after_removal:?}, another mark {wrong_mark:?}, reads {unwritten:?}, the right mark {right:?}"
            )
        },
    )
}

/// A code that names a session is issued while the session exists, and
/// once the session is removed it is refused as session ended and writes
/// nothing. `sessions` is the session store whose sessions `tokens`
/// checks, such as a store on the same table.
///
/// # Errors
///
/// Returns [`Clause::AFencedCodeNeedsItsSession`] otherwise.
pub async fn a_fenced_code_needs_its_session<T: TokenStore, S: SessionStore>(
    tokens: &T,
    sessions: &S,
    contract_fixture: &TokenFixture,
) -> Result<(), Violation> {
    let session = Digest::from_bytes([50; 32]);
    let principal = crate::Principal::with_person(
        contract_fixture.owner.principal_id().into_principal(),
        contract_fixture.owner.clone(),
        TokenFixture::email_of(&contract_fixture.owner),
    );
    unexpected(
        sessions
            .create(
                NewSession::new(session, principal),
                None,
                &SessionRule::default(),
                at(100),
            )
            .await,
    )?;
    let first = contract_fixture.code(51, 100);
    let issued = tokens.issue_code(first.clone(), Some(session)).await;
    unexpected(sessions.remove(&session).await)?;
    let second = contract_fixture.code(52, 100);
    let refused = tokens.issue_code(second.clone(), Some(session)).await;
    let first_use = tokens.use_code(first.digest(), at(101)).await;
    let second_use = tokens.use_code(second.digest(), at(101)).await;
    ensure(
        issued.is_ok()
            && refused == Err(TokenStoreError::SessionEnded)
            && first_use.is_ok()
            && second_use == Err(TokenStoreError::CodeRefused),
        Clause::AFencedCodeNeedsItsSession,
        || {
            format!(
                "with the session {issued:?}, after its removal {refused:?}, uses {first_use:?} and {second_use:?}"
            )
        },
    )
}
