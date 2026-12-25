//! The [`SessionStore`] contract suite. Every function creates the sessions
//! it needs, so the caller passes a new, empty store.

use super::{Clause, People, Violation, ensure, fixture, unexpected};
use crate::{
    Digest, MailDomain, NewSession, Principal, PrincipalId, SESSION_CAP, SESSION_IDLE, SessionRule,
    SessionStore, Timestamp,
};

const START: u64 = 1_000_000;
const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;

/// The people that the suite signs in. The person was admitted by the
/// `domain` rule of example.com, so each clause that reads their session
/// back checks that the store keeps that domain. The other person was
/// admitted by no `domain` rule.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct SessionFixture {
    person: Principal,
    other: Principal,
}

impl SessionFixture {
    /// The standard fixture.
    ///
    /// # Errors
    ///
    /// Returns a [`Violation`] if a constant of the fixture is refused by its
    /// type, which means this crate is broken.
    pub fn standard() -> Result<Self, Violation> {
        Self::of(People::Emails)
    }

    /// The fixture with `people` as its principals. A username principal
    /// carries a verified address beside its username.
    ///
    /// # Errors
    ///
    /// Returns a [`Violation`] if a constant of the fixture is refused by its
    /// type, which means this crate is broken.
    pub fn of(people: People) -> Result<Self, Violation> {
        Ok(Self {
            person: people
                .principal("person")?
                .with_admit_domain(Some(fixture(MailDomain::try_from("example.com"))?)),
            other: people.principal("other")?,
        })
    }

    fn session(&self, tag: u8) -> NewSession {
        NewSession::new(digest(tag), self.person.clone())
    }
}

fn digest(tag: u8) -> Digest {
    Digest::from_bytes([tag; 32])
}

fn at(seconds: u64) -> Timestamp {
    Timestamp::from_secs(seconds)
}

fn rule() -> SessionRule {
    SessionRule::default()
}

/// A session reads back as its principal until 12 hours after it was
/// created, and is unknown from then on.
///
/// # Errors
///
/// Returns [`Clause::ASessionLivesTwelveHoursFromSignIn`] otherwise.
pub async fn a_session_lives_twelve_hours_from_sign_in<S: SessionStore>(
    store: &S,
    contract_fixture: &SessionFixture,
) -> Result<(), Violation> {
    let expires = unexpected(
        store
            .create(contract_fixture.session(1), None, &rule(), at(START))
            .await,
    )?;
    let early = unexpected(
        store
            .principal(&digest(1), &rule(), at(START + 5 * MINUTE))
            .await,
    )?;
    let last = expires_at(store, contract_fixture, START + SESSION_IDLE).await?;
    let end = unexpected(
        store
            .principal(&digest(1), &rule(), at(START + SESSION_IDLE))
            .await,
    )?;
    let unknown = unexpected(store.principal(&digest(9), &rule(), at(START)).await)?;
    ensure(
        expires == at(START + SESSION_IDLE)
            && early.as_ref() == Some(&contract_fixture.person)
            && last
            && end.is_none()
            && unknown.is_none(),
        Clause::ASessionLivesTwelveHoursFromSignIn,
        || format!("expires {expires:?}, early {early:?}, last {last}, end {end:?}"),
    )
}

/// A request less than 10 minutes into the idle life leaves the expiry
/// where it was, and a request after 10 minutes moves it to 12 hours from
/// that request.
///
/// # Errors
///
/// Returns [`Clause::ARequestSlidesTheExpiryAtMostEveryTenMinutes`]
/// otherwise.
pub async fn a_request_slides_the_expiry_at_most_every_ten_minutes<S: SessionStore>(
    store: &S,
    contract_fixture: &SessionFixture,
) -> Result<(), Violation> {
    unexpected(
        store
            .create(contract_fixture.session(1), None, &rule(), at(START))
            .await,
    )?;
    unexpected(
        store
            .principal(&digest(1), &rule(), at(START + 9 * MINUTE))
            .await,
    )?;
    let inside = expires_at(store, contract_fixture, START + SESSION_IDLE).await?;
    unexpected(
        store
            .principal(&digest(1), &rule(), at(START + 11 * MINUTE))
            .await,
    )?;
    let after = expires_at(store, contract_fixture, START + 11 * MINUTE + SESSION_IDLE).await?;
    let idle = unexpected(
        store
            .principal(&digest(1), &rule(), at(START + 11 * MINUTE + SESSION_IDLE))
            .await,
    )?;
    ensure(
        inside && after && idle.is_none(),
        Clause::ARequestSlidesTheExpiryAtMostEveryTenMinutes,
        || format!("inside {inside}, after {after}, idle {idle:?}"),
    )
}

/// Whether the person's only session, `digest(1)`, expires at `expires`:
/// the person holds it and it reads back one second before, and the person
/// holds it no longer at it. The probe extends nothing:
/// [`SessionStore::holds`] only reads, and a rule with no idle life never
/// extends a live session. It does not read the session at `expires`,
/// because a store may delete an expired session it reads; each clause
/// reads it then as its last step.
async fn expires_at<S: SessionStore>(
    store: &S,
    contract_fixture: &SessionFixture,
    expires: u64,
) -> Result<bool, Violation> {
    let person = contract_fixture.person.id();
    let before = unexpected(store.holds(person, at(expires - 1)).await)?;
    let read = store
        .principal(&digest(1), &SessionRule::new(0), at(expires - 1))
        .await;
    let record = unexpected(read)?.is_some();
    let at_expiry = unexpected(store.holds(person, at(expires)).await)?;
    Ok(before && record && !at_expiry)
}

/// A session used every 11 hours stops sliding at 7 days after sign-in,
/// and is unknown from then on.
///
/// # Errors
///
/// Returns [`Clause::ASessionEndsSevenDaysAfterSignIn`] otherwise.
pub async fn a_session_ends_seven_days_after_sign_in<S: SessionStore>(
    store: &S,
    contract_fixture: &SessionFixture,
) -> Result<(), Violation> {
    unexpected(
        store
            .create(contract_fixture.session(1), None, &rule(), at(START))
            .await,
    )?;
    let mut now = START;
    while now + 11 * HOUR < START + SESSION_CAP {
        now += 11 * HOUR;
        unexpected(store.principal(&digest(1), &rule(), at(now)).await)?;
    }
    let expiry = expires_at(store, contract_fixture, START + SESSION_CAP).await?;
    let before = unexpected(
        store
            .principal(&digest(1), &rule(), at(START + SESSION_CAP - 1))
            .await,
    )?;
    let end = unexpected(
        store
            .principal(&digest(1), &rule(), at(START + SESSION_CAP))
            .await,
    )?;
    ensure(
        expiry && before.is_some() && end.is_none(),
        Clause::ASessionEndsSevenDaysAfterSignIn,
        || format!("expiry {expiry}, before {before:?}, end {end:?}"),
    )
}

/// A person's ninth session ends the one with the earliest expiry, and
/// another person's sessions are unaffected.
///
/// # Errors
///
/// Returns [`Clause::APersonHoldsEightSessions`] otherwise.
pub async fn a_person_holds_eight_sessions<S: SessionStore>(
    store: &S,
    contract_fixture: &SessionFixture,
) -> Result<(), Violation> {
    let rest = NewSession::new(digest(100), contract_fixture.other.clone());
    unexpected(store.create(rest, None, &rule(), at(START)).await)?;
    for tag in 1..=9_u8 {
        let now = at(START + u64::from(tag) * MINUTE);
        unexpected(
            store
                .create(contract_fixture.session(tag), None, &rule(), now)
                .await,
        )?;
    }
    let now = at(START + 10 * MINUTE);
    let first = unexpected(store.principal(&digest(1), &rule(), now).await)?;
    let second = unexpected(store.principal(&digest(2), &rule(), now).await)?;
    let ninth = unexpected(store.principal(&digest(9), &rule(), now).await)?;
    let other = unexpected(store.principal(&digest(100), &rule(), now).await)?;
    ensure(
        first.is_none() && second.is_some() && ninth.is_some() && other.is_some(),
        Clause::APersonHoldsEightSessions,
        || format!("first {first:?}, second {second:?}, ninth {ninth:?}, other {other:?}"),
    )
}

/// A sign-in that names the browser's old session ends it in the step that
/// creates the new one, and an old session that is not live changes
/// nothing.
///
/// # Errors
///
/// Returns [`Clause::ASignInReplacesTheOldSession`] otherwise.
pub async fn a_sign_in_replaces_the_old_session<S: SessionStore>(
    store: &S,
    contract_fixture: &SessionFixture,
) -> Result<(), Violation> {
    let now = at(START);
    unexpected(
        store
            .create(contract_fixture.session(1), None, &rule(), now)
            .await,
    )?;
    unexpected(
        store
            .create(contract_fixture.session(2), Some(digest(1)), &rule(), now)
            .await,
    )?;
    unexpected(
        store
            .create(contract_fixture.session(3), Some(digest(77)), &rule(), now)
            .await,
    )?;
    let old = unexpected(store.principal(&digest(1), &rule(), now).await)?;
    let new = unexpected(store.principal(&digest(2), &rule(), now).await)?;
    let third = unexpected(store.principal(&digest(3), &rule(), now).await)?;
    ensure(
        old.is_none() && new.is_some() && third.is_some(),
        Clause::ASignInReplacesTheOldSession,
        || format!("old {old:?}, new {new:?}, third {third:?}"),
    )
}

/// A removed session is unknown, a removal of an unknown session changes
/// nothing, and removing one person's session leaves another's.
///
/// # Errors
///
/// Returns [`Clause::RemovingEndsSessions`] otherwise.
pub async fn removing_ends_sessions<S: SessionStore>(
    store: &S,
    contract_fixture: &SessionFixture,
) -> Result<(), Violation> {
    let now = at(START);
    for tag in 1..=3_u8 {
        unexpected(
            store
                .create(contract_fixture.session(tag), None, &rule(), now)
                .await,
        )?;
    }
    let other = NewSession::new(digest(100), contract_fixture.other.clone());
    unexpected(store.create(other, None, &rule(), now).await)?;
    unexpected(store.remove(&digest(1)).await)?;
    unexpected(store.remove(&digest(55)).await)?;
    let one = unexpected(store.principal(&digest(1), &rule(), now).await)?;
    let two = unexpected(store.principal(&digest(2), &rule(), now).await)?;
    let kept = unexpected(store.principal(&digest(100), &rule(), now).await)?;
    ensure(
        one.is_none() && two.is_some() && kept.is_some(),
        Clause::RemovingEndsSessions,
        || format!("one {one:?}, two {two:?}, kept {kept:?}"),
    )
}

/// A person holds a session while one is live, and not after the last
/// expires or is removed.
///
/// # Errors
///
/// Returns [`Clause::HoldsFollowsLiveSessions`] otherwise.
pub async fn holds_follows_live_sessions<S: SessionStore>(
    store: &S,
    contract_fixture: &SessionFixture,
) -> Result<(), Violation> {
    let person = contract_fixture.person.id();
    let before = unexpected(store.holds(person, at(START)).await)?;
    unexpected(
        store
            .create(contract_fixture.session(1), None, &rule(), at(START))
            .await,
    )?;
    let live = unexpected(store.holds(person, at(START + HOUR)).await)?;
    let other = unexpected(
        store
            .holds(contract_fixture.other.id(), at(START + HOUR))
            .await,
    )?;
    let expired = unexpected(store.holds(person, at(START + SESSION_IDLE)).await)?;
    unexpected(store.remove(&digest(1)).await)?;
    let removed = unexpected(store.holds(person, at(START + HOUR)).await)?;
    ensure(
        !before && live && !other && !expired && !removed,
        Clause::HoldsFollowsLiveSessions,
        || {
            format!(
                "before {before:?}, live {live:?}, other {other:?}, expired {expired:?}, removed {removed:?}"
            )
        },
    )
}

/// The sessions of a person are each session whose address or person is
/// theirs, live or expired, under any principal id, and no other person's.
///
/// # Errors
///
/// Returns [`Clause::TheSessionsOfAPersonAreFound`] otherwise.
pub async fn the_sessions_of_a_person_are_found<S: SessionStore>(
    store: &S,
    contract_fixture: &SessionFixture,
) -> Result<(), Violation> {
    let held = &contract_fixture.person;
    let person = unexpected(held.person().cloned().ok_or("the fixture names no person"))?;
    let elsewhere = Principal::with_person(
        fixture(PrincipalId::try_from("an-older-entry"))?,
        person.clone(),
        held.email().cloned(),
    );
    let sessions = [
        NewSession::new(digest(60), held.clone()),
        NewSession::new(digest(61), elsewhere),
        NewSession::new(digest(63), contract_fixture.other.clone()),
    ];
    let late = at(START + 2 * SESSION_CAP);
    for session in sessions {
        unexpected(store.create(session, None, &rule(), late).await)?;
    }
    // A session created long before the others has expired, and it is
    // created last, so that no later sign-in sweeps it away first.
    let early = at(START);
    unexpected(
        store
            .create(
                NewSession::new(digest(62), held.clone()),
                None,
                &rule(),
                early,
            )
            .await,
    )?;
    let mut found = unexpected(store.sessions_of(&person).await)?;
    found.sort();
    let wanted = vec![digest(60), digest(61), digest(62)];
    ensure(
        found == wanted,
        Clause::TheSessionsOfAPersonAreFound,
        || format!("found {found:?}, wanted {wanted:?}"),
    )
}
