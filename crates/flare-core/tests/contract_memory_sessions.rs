//! Runs the session store and sealing key suites against the in-memory
//! stores, so each suite is known to pass on a correct implementation.
#![cfg(test)]

use flare_core::contract::sealing_keys::{self, KeyFixture};
use flare_core::contract::session_store::{self, SessionFixture};
use flare_core::contract::{Clause, People, Threads, block_on};
use flare_core::memory::{MemorySealingKeys, MemorySessionStore};
use flare_core::{
    Digest, NewSession, Person, Principal, PrincipalId, SessionRule, SessionStore,
    SessionStoreError, Timestamp,
};

macro_rules! suite {
    ($module:ident, $store:ident, $fixture:ident; $($name:ident),* $(,)?) => {$(
        #[test]
        fn $name() {
            let fixture = $fixture::standard().unwrap();
            block_on($module::$name(&$store::new(), &fixture)).unwrap();
        }
    )*};
}

macro_rules! people_suite {
    ($module:ident, $store:ident, $fixture:ident; $($name:ident),* $(,)?) => {$(
        #[test]
        fn $name() {
            for people in People::ALL {
                let fixture = $fixture::of(people).unwrap();
                block_on($module::$name(&$store::new(), &fixture)).unwrap();
            }
        }
    )*};
}

people_suite!(session_store, MemorySessionStore, SessionFixture;
    a_session_lives_twelve_hours_from_sign_in,
    a_request_slides_the_expiry_at_most_every_ten_minutes,
    a_session_ends_seven_days_after_sign_in,
    a_person_holds_eight_sessions,
    a_sign_in_replaces_the_old_session,
    removing_ends_sessions,
    holds_follows_live_sessions,
    the_sessions_of_a_person_are_found,
);

suite!(sealing_keys, MemorySealingKeys, KeyFixture;
    the_first_call_writes_key_one,
    rotation_waits_thirty_days,
    an_old_key_reads_for_one_hour_after_rotation,
);

#[test]
fn concurrent_calls_agree_on_one_key() {
    let fixture = KeyFixture::standard().unwrap();
    let store = MemorySealingKeys::new();
    block_on(sealing_keys::concurrent_calls_agree_on_one_key(
        &store, &fixture, &Threads,
    ))
    .unwrap();
}

/// A store whose session record ends one second before the session's
/// links do: `principal` reads each session as if one second later, and
/// `holds` reads the links as they are.
struct RecordEndsEarly(MemorySessionStore);

impl SessionStore for RecordEndsEarly {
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
        let later = Timestamp::from_secs(now.as_secs() + 1);
        self.0.principal(digest, rule, later).await
    }

    async fn holds(
        &self,
        sign_in: &PrincipalId,
        now: Timestamp,
    ) -> Result<bool, SessionStoreError> {
        self.0.holds(sign_in, now).await
    }

    async fn remove(&self, digest: &Digest) -> Result<(), SessionStoreError> {
        self.0.remove(digest).await
    }

    async fn sessions_of(&self, person: &Person) -> Result<Vec<Digest>, SessionStoreError> {
        self.0.sessions_of(person).await
    }
}

#[test]
fn the_session_contract_refuses_a_store_whose_session_record_ends_before_its_links() {
    let fixture = SessionFixture::standard().unwrap();
    let store = RecordEndsEarly(MemorySessionStore::new());
    let broken = block_on(session_store::a_session_lives_twelve_hours_from_sign_in(
        &store, &fixture,
    ));
    assert_eq!(
        broken.map_err(|violation| violation.clause()),
        Err(Clause::ASessionLivesTwelveHoursFromSignIn)
    );
}
