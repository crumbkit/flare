//! Shares granted to a team that flare keeps: each team flare creates gets
//! an id of its own, a grant records it, and the grant opens only while a
//! team of its name keeps that id. A team created before teams had ids
//! keeps none, and its grants keep opening to its members.
#![cfg(test)]

#[path = "support/sharing_stores.rs"]
#[expect(dead_code, reason = "this file uses only the shared-store handle")]
mod sharing_stores;

use flare_core::contract::block_on;
use flare_core::memory::{
    MemoryGrantStore, MemoryShareStore, MemoryTeamStore, sequential_team_bits,
};
use flare_core::{
    Admission, DocumentText, FlareTeams, Grant, GrantRevoke, GrantStore, GrantStoreError,
    GrantWrite, Group, ListKey, Listing, MailDomain, Person, Principal, PrincipalId, Reader,
    ShareContent, ShareError, ShareId, ShareTitle, Shares, Team, TeamId, TeamName, TeamState,
    TeamStore, Teams, TeamsError, Timestamp,
};
use sharing_stores::Shared;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

type Action = Box<dyn FnOnce() + Send>;

/// A grant store that runs an action right after the next grant it
/// writes, before the service reads the team again, and answers
/// unavailable to every revoke while `refuse_revokes` is set.
struct AfterWrite {
    inner: Shared<MemoryGrantStore>,
    action: Mutex<Option<Action>>,
    refuse_revokes: AtomicBool,
}

impl AfterWrite {
    fn new(inner: Shared<MemoryGrantStore>) -> Self {
        Self {
            inner,
            action: Mutex::new(None),
            refuse_revokes: AtomicBool::new(false),
        }
    }
}

impl GrantStore for AfterWrite {
    async fn grant(&self, write: GrantWrite) -> Result<Grant, GrantStoreError> {
        let granted = self.inner.grant(write).await;
        let action = flare_core::lock::recovered(&self.action).take();
        if let Some(action) = action {
            action();
        }
        granted
    }

    async fn revoke(&self, revoke: GrantRevoke) -> Result<(), GrantStoreError> {
        if self.refuse_revokes.load(Ordering::SeqCst) {
            return Err(GrantStoreError::Unavailable);
        }
        self.inner.revoke(revoke).await
    }

    async fn get(
        &self,
        share: &ShareId,
        grantee: &Reader,
    ) -> Result<Option<Grant>, GrantStoreError> {
        self.inner.get(share, grantee).await
    }

    async fn of_share(&self, share: &ShareId) -> Result<Vec<Grant>, GrantStoreError> {
        self.inner.of_share(share).await
    }

    async fn granted_page(
        &self,
        grantee: &Reader,
        after: Option<&ListKey>,
        limit: usize,
    ) -> Result<Listing<Grant>, GrantStoreError> {
        self.inner.granted_page(grantee, after, limit).await
    }
}

fn email(name: &str) -> Person {
    Person::try_from(format!("{name}@example.com").as_str()).unwrap()
}

fn person(name: &str) -> Principal {
    let address = format!("{name}@example.com");
    Principal::with_person(
        PrincipalId::try_from(address.as_str()).unwrap(),
        Person::try_from(address.as_str()).unwrap(),
        None,
    )
}

fn name() -> TeamName {
    TeamName::try_from("design").unwrap()
}

fn design() -> Group {
    Group::Team(name())
}

fn share_id() -> ShareId {
    ShareId::from_random([1; 16])
}

/// One second, so a team created again in the same second as the first
/// has the same creation time.
fn at() -> Timestamp {
    Timestamp::from_secs(5)
}

type Teamed<G> = Shares<Shared<MemoryShareStore>, G, FlareTeams<MemoryTeamStore>>;

fn shares<G: GrantStore>(
    store: &Shared<MemoryShareStore>,
    grants: G,
    teams: &MemoryTeamStore,
) -> Teamed<G> {
    Shares::new(store.clone(), grants)
        .with_teams(FlareTeams::new(teams.clone(), sequential_team_bits))
        .admitting(
            Admission::Domain(MailDomain::try_from("example.com").unwrap()),
            false,
        )
}

/// alice's team design with bob as a member, and alice's share.
fn alices_share<G: GrantStore>(shares: &Teamed<G>) -> Team {
    let teams = shares.teams();
    let team = block_on(teams.create(&email("alice"), name(), at())).unwrap();
    block_on(teams.add(&email("alice"), &name(), &email("bob"))).unwrap();
    let content = ShareContent::Document(DocumentText::try_from("# Notes\n").unwrap());
    let title = ShareTitle::try_from("Plan").unwrap();
    block_on(shares.create(&person("alice"), share_id(), title, content, at())).unwrap();
    team
}

/// Removes design from the store as a finished delete does, but leaves its
/// grants in place, then lets carol create design again, with dave in it.
fn replace_design(store: &MemoryTeamStore) {
    block_on(store.mark_deleting(&name())).unwrap();
    for member in block_on(store.members(&name())).unwrap() {
        block_on(store.remove(&name(), &member)).unwrap();
    }
    block_on(store.forget(&name())).unwrap();
    let teams = FlareTeams::new(store.clone(), sequential_team_bits);
    block_on(teams.create(&email("carol"), name(), at())).unwrap();
    block_on(teams.add(&email("carol"), &name(), &email("dave"))).unwrap();
}

#[test]
fn a_grant_recorded_for_a_removed_team_does_not_open_to_a_new_team_of_its_name() {
    let store = MemoryTeamStore::new();
    let share_store = Shared(Arc::new(MemoryShareStore::new()));
    let shares = shares(&share_store, MemoryGrantStore::new(), &store);
    alices_share(&shares);
    block_on(shares.grant_group(&person("alice"), &share_id(), &design(), at())).unwrap();
    replace_design(&store);
    let opened = block_on(shares.open(&person("dave"), &share_id(), None));
    assert_eq!(opened.err(), Some(ShareError::NotFound));
    let listed = block_on(shares.listed_grants(&person("alice"), &share_id())).unwrap();
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert!(listed[0].dormant, "{listed:?}");
}

#[test]
fn a_grant_that_records_no_id_does_not_open_to_a_new_team_of_its_name() {
    let store = MemoryTeamStore::new();
    let older = Team::new(name(), email("alice"), at(), TeamState::Active, 1);
    block_on(store.create(&older)).unwrap();
    let share_store = Shared(Arc::new(MemoryShareStore::new()));
    let shares = shares(&share_store, MemoryGrantStore::new(), &store);
    let content = ShareContent::Document(DocumentText::try_from("# Notes\n").unwrap());
    let title = ShareTitle::try_from("Plan").unwrap();
    block_on(shares.create(&person("alice"), share_id(), title, content, at())).unwrap();
    let granted =
        block_on(shares.grant_group(&person("alice"), &share_id(), &design(), at())).unwrap();
    assert_eq!(granted.team_id(), None);
    replace_design(&store);
    let opened = block_on(shares.open(&person("dave"), &share_id(), None));
    assert_eq!(opened.err(), Some(ShareError::NotFound));
    let listed = block_on(shares.listed_grants(&person("alice"), &share_id())).unwrap();
    assert!(listed[0].dormant, "{listed:?}");
}

#[test]
fn a_grant_whose_removal_fails_after_its_team_was_replaced_opens_nothing_to_the_new_team() {
    let store = MemoryTeamStore::new();
    let share_store = Shared(Arc::new(MemoryShareStore::new()));
    let grant_store = Shared(Arc::new(MemoryGrantStore::new()));
    let after = Shared(Arc::new(AfterWrite::new(grant_store.clone())));
    let alices = shares(&share_store, after.clone(), &store);
    let team = alices_share(&alices);
    after.0.refuse_revokes.store(true, Ordering::SeqCst);
    let replaced = store.clone();
    *flare_core::lock::recovered(&after.0.action) = Some(Box::new(move || {
        replace_design(&replaced);
    }));
    let refused = block_on(alices.grant_group(&person("alice"), &share_id(), &design(), at()));
    assert_eq!(refused.err(), Some(ShareError::Unavailable));
    let left = block_on(grant_store.get(&share_id(), &Reader::Group(design()))).unwrap();
    assert_eq!(
        left.as_ref().and_then(Grant::team_id),
        team.id(),
        "{left:?}"
    );
    let opened = block_on(alices.open(&person("dave"), &share_id(), None));
    assert_eq!(opened.err(), Some(ShareError::NotFound));
    let listed = block_on(alices.listed_grants(&person("alice"), &share_id())).unwrap();
    assert!(listed[0].dormant, "{listed:?}");
}

#[test]
fn a_grant_to_a_stored_team_opens_to_its_members_while_the_team_stays() {
    let store = MemoryTeamStore::new();
    let share_store = Shared(Arc::new(MemoryShareStore::new()));
    let shares = shares(&share_store, MemoryGrantStore::new(), &store);
    let team = alices_share(&shares);
    let granted =
        block_on(shares.grant_group(&person("alice"), &share_id(), &design(), at())).unwrap();
    assert!(team.id().is_some(), "{team:?}");
    assert_eq!(granted.team_id(), team.id());
    assert!(block_on(shares.open(&person("bob"), &share_id(), None)).is_ok());
    let listed = block_on(shares.listed_grants(&person("alice"), &share_id())).unwrap();
    assert!(!listed[0].dormant, "{listed:?}");
}

#[test]
fn a_grant_undone_after_its_team_was_replaced_leaves_the_grant_written_for_the_new_team() {
    let store = MemoryTeamStore::new();
    let share_store = Shared(Arc::new(MemoryShareStore::new()));
    let grant_store = Shared(Arc::new(MemoryGrantStore::new()));
    let after = Shared(Arc::new(AfterWrite::new(grant_store.clone())));
    let alices = shares(&share_store, after.clone(), &store);
    alices_share(&alices);
    let second = Arc::new(shares(&share_store, grant_store.clone(), &store));
    // Right after alice's grant is written, design is removed and created
    // again, and a second request grants the new design on the share.
    let (other_request, replaced) = (Arc::clone(&second), store.clone());
    *flare_core::lock::recovered(&after.0.action) = Some(Box::new(move || {
        replace_design(&replaced);
        let teams = other_request.teams();
        block_on(teams.add(&email("carol"), &name(), &email("alice"))).unwrap();
        block_on(other_request.grant_group(&person("alice"), &share_id(), &design(), at()))
            .unwrap();
    }));
    let refused = block_on(alices.grant_group(&person("alice"), &share_id(), &design(), at()));
    assert_eq!(refused.err(), Some(ShareError::TeamNotFound(name())));
    let new_id = block_on(store.get(&name())).unwrap().unwrap().id().cloned();
    let kept = block_on(grant_store.get(&share_id(), &Reader::Group(design()))).unwrap();
    assert!(new_id.is_some());
    assert_eq!(
        kept.as_ref().and_then(Grant::team_id),
        new_id.as_ref(),
        "{kept:?}"
    );
    assert!(block_on(second.open(&person("dave"), &share_id(), None)).is_ok());
}

#[test]
fn a_team_stored_without_an_id_keeps_opening_its_grants_to_its_members() {
    let store = MemoryTeamStore::new();
    let older = Team::new(name(), email("alice"), at(), TeamState::Active, 1);
    block_on(store.create(&older)).unwrap();
    let share_store = Shared(Arc::new(MemoryShareStore::new()));
    let shares = shares(&share_store, MemoryGrantStore::new(), &store);
    let teams = shares.teams();
    block_on(teams.add(&email("alice"), &name(), &email("bob"))).unwrap();
    let content = ShareContent::Document(DocumentText::try_from("# Notes\n").unwrap());
    let title = ShareTitle::try_from("Plan").unwrap();
    block_on(shares.create(&person("alice"), share_id(), title, content, at())).unwrap();
    let granted =
        block_on(shares.grant_group(&person("alice"), &share_id(), &design(), at())).unwrap();
    assert_eq!(granted.team_id(), None);
    assert_eq!(block_on(teams.directory_id(&name())).unwrap(), None);
    assert!(block_on(shares.open(&person("bob"), &share_id(), None)).is_ok());
}

#[test]
fn two_teams_created_under_one_name_get_different_ids() {
    let store = MemoryTeamStore::new();
    let teams = FlareTeams::new(store.clone(), sequential_team_bits);
    let first = block_on(teams.create(&email("alice"), name(), at())).unwrap();
    let again = block_on(teams.create(&email("alice"), name(), at())).unwrap();
    assert_eq!(
        again.id(),
        first.id(),
        "a repeated create answers the same id"
    );
    replace_design(&store);
    let second = block_on(store.get(&name())).unwrap().unwrap();
    assert!(first.id().is_some() && second.id().is_some());
    assert_ne!(first.id(), second.id());
    assert_eq!(
        block_on(teams.directory_id(&name())).unwrap().as_ref(),
        second.id()
    );
}

#[test]
fn a_stored_team_id_is_f_and_26_base32_characters() {
    let id = TeamId::from_random([0xff; 16]);
    let text = id.as_str();
    assert_eq!(text.len(), 27, "{text}");
    assert!(text.starts_with('f'), "{text}");
    assert!(
        text[1..]
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte.is_ascii_lowercase()),
        "{text}"
    );
    assert_ne!(TeamId::from_random([0; 16]), id);
    assert_eq!(TeamId::try_from(text), Ok(id));
}

#[test]
fn a_create_without_random_bits_answers_unavailable_and_writes_nothing() {
    let store = MemoryTeamStore::new();
    let teams = FlareTeams::new(store.clone(), |_| false);
    let created = block_on(teams.create(&email("alice"), name(), at()));
    assert_eq!(created.err(), Some(TeamsError::Unavailable));
    assert_eq!(block_on(store.get(&name())).unwrap(), None);
    assert!(
        block_on(store.teams_of(&email("alice")))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_stored_team_answers_its_id_in_every_read_and_none_once_deleting() {
    let store = MemoryTeamStore::new();
    let teams = FlareTeams::new(store.clone(), sequential_team_bits);
    let team = block_on(teams.create(&email("alice"), name(), at())).unwrap();
    assert!(team.id().is_some(), "{team:?}");
    assert_eq!(
        block_on(teams.directory_id(&name())).unwrap().as_ref(),
        team.id()
    );
    let joined = block_on(teams.joined(&email("alice"))).unwrap();
    assert_eq!(joined.len(), 1);
    assert_eq!(joined[0].id(), team.id());
    let listing = block_on(teams.listing(&name())).unwrap().unwrap();
    assert_eq!((listing.since(), listing.id()), (at(), team.id()));
    block_on(teams.add(&email("alice"), &name(), &email("bob"))).unwrap();
    let moved = block_on(teams.transfer(&email("alice"), &name(), &email("bob"))).unwrap();
    assert_eq!(moved.id(), team.id());
    assert_eq!(
        block_on(store.get(&name())).unwrap().unwrap().id(),
        team.id()
    );
    block_on(teams.delete(&email("bob"), &name())).unwrap();
    assert_eq!(block_on(teams.directory_id(&name())).unwrap(), None);
    assert_eq!(block_on(teams.listing(&name())).unwrap(), None);
    assert!(block_on(teams.joined(&email("alice"))).unwrap().is_empty());
}
