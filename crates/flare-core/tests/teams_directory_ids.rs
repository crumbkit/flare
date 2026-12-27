//! Shares granted to a directory team, whose teams document gives each
//! team its directory id: a grant records the id it saw, a grant whose
//! team's id changed while it was written removes itself, and a stored
//! grant that records no id opens nothing.
#![cfg(test)]

#[path = "support/sharing_stores.rs"]
#[expect(
    dead_code,
    reason = "this file uses only the shared-store handle and the interleaving grant store"
)]
mod sharing_stores;

use flare_core::contract::block_on;
use flare_core::memory::{
    MemoryCommentStore, MemoryCursorStore, MemoryGrantStore, MemoryResponseStore, MemorySequence,
    MemoryShareStore,
};
use flare_core::moment::Moment;
use flare_core::{
    Admission, AllAdmitted, DirectoryTeamId, DocumentTeams, DocumentText, DocumentUnreadable,
    FlareError, Flares, Grant, GrantRevoke, GrantStore, GrantStoreError, GrantWrite, Grantee,
    Group, IdentityKind, ListKey, Listing, MailDomain, NewFlare, Person, Principal, PrincipalId,
    Reader, ShareContent, ShareError, ShareId, ShareTitle, Shares, TeamName, Teams, TeamsDocument,
    TeamsError, Timestamp,
};
use sharing_stores::{InterleavingGrants, Shared};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A teams document in which design, directory id `g-design`, has alice
/// and bob.
struct Fixed;

impl TeamsDocument for Fixed {
    async fn read(&self) -> Result<Vec<u8>, DocumentUnreadable> {
        Ok(br#"{"teams": {"design": {"id": "g-design", "members": ["alice@example.com", "bob@example.com"]}}}"#.to_vec())
    }
}

/// A teams document whose text a test sets.
#[derive(Clone)]
struct Written(Arc<Mutex<&'static [u8]>>);

impl TeamsDocument for Written {
    async fn read(&self) -> Result<Vec<u8>, DocumentUnreadable> {
        Ok(flare_core::lock::recovered(&self.0).to_vec())
    }
}

/// Directory teams whose answer for design's id turns to `g-new` from the
/// read numbered `shift_at` on, counted from 1, when `shift_at` is not 0.
struct Shifting {
    inner: DocumentTeams<Fixed>,
    reads: AtomicUsize,
    shift_at: AtomicUsize,
}

impl Teams for Shifting {
    async fn teams_of(&self, person: &Person) -> Result<Vec<TeamName>, TeamsError> {
        self.inner.teams_of(person).await
    }

    async fn exists(&self, team: &TeamName) -> Result<bool, TeamsError> {
        self.inner.exists(team).await
    }

    async fn members(&self, team: &TeamName) -> Result<Vec<Person>, TeamsError> {
        self.inner.members(team).await
    }

    async fn directory_id(&self, team: &TeamName) -> Result<Option<DirectoryTeamId>, TeamsError> {
        let read = self.reads.fetch_add(1, Ordering::SeqCst) + 1;
        let shift_at = self.shift_at.load(Ordering::SeqCst);
        if shift_at != 0 && read >= shift_at {
            return Ok(Some(DirectoryTeamId::try_from("g-new").unwrap()));
        }
        self.inner.directory_id(team).await
    }
}

/// A grant store that, while `forget` is set, reads every grant back with
/// no directory id, as a grant written before grants recorded one.
#[derive(Default)]
struct Forgetful {
    inner: MemoryGrantStore,
    forget: Arc<AtomicBool>,
    /// While set, every grant written reads back with no directory id, as
    /// one written before grants recorded one, until it is written again.
    blank: Arc<AtomicBool>,
    blanked: Mutex<HashSet<(ShareId, Reader)>>,
}

impl Forgetful {
    fn seen(&self, grant: Grant) -> Grant {
        let key = (grant.share().clone(), grant.reader());
        let forgotten = self.forget.load(Ordering::SeqCst)
            || flare_core::lock::recovered(&self.blanked).contains(&key);
        match grant.grantee() {
            Grantee::Team { name, .. } if forgotten => Grant::new(
                grant.share().clone(),
                Grantee::Team {
                    name: name.clone(),
                    id: None,
                },
                grant.granted_by().clone(),
                grant.created(),
            ),
            Grantee::Team { .. } | Grantee::Person { .. } | Grantee::Everyone { .. } => grant,
        }
    }
}

impl GrantStore for Forgetful {
    async fn grant(&self, write: GrantWrite) -> Result<Grant, GrantStoreError> {
        let granted = self.inner.grant(write).await?;
        let key = (granted.share().clone(), granted.reader());
        let mut blanked = flare_core::lock::recovered(&self.blanked);
        if self.blank.load(Ordering::SeqCst) {
            blanked.insert(key);
        } else {
            blanked.remove(&key);
        }
        drop(blanked);
        Ok(self.seen(granted))
    }

    async fn revoke(&self, revoke: GrantRevoke) -> Result<(), GrantStoreError> {
        self.inner.revoke(revoke).await
    }

    async fn get(
        &self,
        share: &ShareId,
        grantee: &Reader,
    ) -> Result<Option<Grant>, GrantStoreError> {
        Ok(self.inner.get(share, grantee).await?.map(|g| self.seen(g)))
    }

    async fn of_share(&self, share: &ShareId) -> Result<Vec<Grant>, GrantStoreError> {
        let grants = self.inner.of_share(share).await?;
        Ok(grants.into_iter().map(|grant| self.seen(grant)).collect())
    }

    async fn granted_page(
        &self,
        grantee: &Reader,
        after: Option<&ListKey>,
        limit: usize,
    ) -> Result<Listing<Grant>, GrantStoreError> {
        // The tests list a handful of grants, so no page here is cut short
        // and the page is rebuilt whole.
        let page = self.inner.granted_page(grantee, after, limit).await?;
        let items = page
            .into_items()
            .into_iter()
            .map(|g| self.seen(g))
            .collect();
        Ok(Listing::new(items))
    }
}

fn person(name: &str) -> Principal {
    let address = format!("{name}@example.com");
    Principal::with_person(
        PrincipalId::try_from(address.as_str()).unwrap(),
        Person::try_from(address.as_str()).unwrap(),
        None,
    )
}

fn design() -> Group {
    Group::Team(TeamName::try_from("design").unwrap())
}

fn id(byte: u8) -> ShareId {
    ShareId::from_random([byte; 16])
}

fn flare(byte: u8, groups: Vec<Group>) -> NewFlare {
    NewFlare::new(
        id(byte),
        ShareTitle::try_from("Plan").unwrap(),
        ShareContent::Document(DocumentText::try_from("# Notes\n").unwrap()),
        Vec::new(),
        Vec::new(),
    )
    .with_groups(groups)
}

type Service<G, T> =
    Flares<MemoryShareStore, G, MemoryResponseStore, MemoryCommentStore, MemoryCursorStore, T>;

fn service<G: GrantStore, T: Teams>(grants: G, teams: T) -> Service<G, T> {
    let sequence = MemorySequence::new();
    Flares::new(
        MemoryShareStore::new(),
        grants,
        MemoryResponseStore::with_sequence(sequence.clone()),
        MemoryCommentStore::with_sequence(sequence),
        MemoryCursorStore::new(),
        AllAdmitted,
    )
    .with_teams(teams)
    .admitting(
        Admission::Domain(MailDomain::try_from("example.com").unwrap()),
        false,
    )
}

fn shifting() -> Shifting {
    Shifting {
        inner: block_on(DocumentTeams::load(Fixed, IdentityKind::Email)).unwrap(),
        reads: AtomicUsize::new(0),
        shift_at: AtomicUsize::new(0),
    }
}

#[test]
fn a_team_grant_whose_directory_id_changes_while_it_is_written_removes_itself() {
    let flares = service(MemoryGrantStore::new(), shifting());
    let at = Timestamp::from_secs(5);
    block_on(flares.share(&person("alice"), flare(1, Vec::new()), at)).unwrap();
    // The grant reads design's id twice before its write and once after
    // it, and the read after the write answers the new id.
    let teams = flares.shares().teams();
    teams
        .shift_at
        .store(teams.reads.load(Ordering::SeqCst) + 3, Ordering::SeqCst);
    let refused = block_on(
        flares
            .shares()
            .grant_group(&person("alice"), &id(1), &design(), at),
    );
    assert_eq!(
        refused.err(),
        Some(ShareError::TeamNotFound(
            TeamName::try_from("design").unwrap()
        ))
    );
    let listed = block_on(flares.shares().listed_grants(&person("alice"), &id(1))).unwrap();
    assert!(listed.is_empty(), "{listed:?}");
    let opened = block_on(flares.shares().open(&person("bob"), &id(1), None));
    assert_eq!(opened.err(), Some(ShareError::NotFound));
}

type Interleaving = Shared<InterleavingGrants<Shared<MemoryGrantStore>>>;

/// A `Shares` over `grants` and the shared share store, reading teams
/// through `teams`.
fn shares<G: GrantStore>(
    store: &Shared<MemoryShareStore>,
    grants: G,
    teams: Shifting,
) -> Shares<Shared<MemoryShareStore>, G, Shifting> {
    Shares::new(store.clone(), grants)
        .with_teams(teams)
        .admitting(
            Admission::Domain(MailDomain::try_from("example.com").unwrap()),
            false,
        )
}

#[test]
fn a_team_grant_undo_leaves_the_grant_another_request_wrote_for_the_new_id() {
    let share_store = Shared(Arc::new(MemoryShareStore::new()));
    let grant_store = Shared(Arc::new(MemoryGrantStore::new()));
    let interleaving: Interleaving = Shared(Arc::new(InterleavingGrants::new(grant_store.clone())));
    let alices = shares(&share_store, interleaving.clone(), shifting());
    let moved = shifting();
    moved.shift_at.store(1, Ordering::SeqCst);
    let second = Arc::new(shares(&share_store, grant_store.clone(), moved));
    let at = Timestamp::from_secs(5);
    let content = ShareContent::Document(DocumentText::try_from("# Notes\n").unwrap());
    let title = ShareTitle::try_from("Plan").unwrap();
    block_on(alices.create(&person("alice"), id(1), title, content, at)).unwrap();
    // Alice's grant reads design's id twice before its write and once
    // after it; the third read answers the new id. A second request of
    // hers, which reads the new id, lands between that write and the undo.
    let teams = alices.teams();
    teams
        .shift_at
        .store(teams.reads.load(Ordering::SeqCst) + 3, Ordering::SeqCst);
    let ran = Arc::new(AtomicBool::new(false));
    let (arming, racing, done) = (interleaving.clone(), Arc::clone(&second), Arc::clone(&ran));
    interleaving.0.arm(move || {
        arming.0.arm(move || {
            let granted = block_on(racing.grant_group(&person("alice"), &id(1), &design(), at));
            assert_eq!(
                granted.unwrap().team_id().map(DirectoryTeamId::as_str),
                Some("g-new")
            );
            done.store(true, Ordering::SeqCst);
        });
    });
    let refused = block_on(alices.grant_group(&person("alice"), &id(1), &design(), at));
    assert_eq!(
        refused.err(),
        Some(ShareError::TeamNotFound(
            TeamName::try_from("design").unwrap()
        ))
    );
    assert!(
        ran.load(Ordering::SeqCst),
        "the second grant ran before the undo"
    );
    let kept = block_on(grant_store.get(&id(1), &Reader::Group(design()))).unwrap();
    let kept_id = kept
        .as_ref()
        .and_then(Grant::team_id)
        .map(DirectoryTeamId::as_str);
    assert_eq!(kept_id, Some("g-new"), "{kept:?}");
    assert!(block_on(second.open(&person("bob"), &id(1), None)).is_ok());
}

#[test]
fn a_team_grant_whose_directory_id_holds_records_it_and_opens_to_members() {
    let flares = service(MemoryGrantStore::new(), shifting());
    let at = Timestamp::from_secs(5);
    block_on(flares.share(&person("alice"), flare(1, Vec::new()), at)).unwrap();
    let granted = block_on(
        flares
            .shares()
            .grant_group(&person("alice"), &id(1), &design(), at),
    )
    .unwrap();
    assert_eq!(
        granted.team_id(),
        Some(&DirectoryTeamId::try_from("g-design").unwrap())
    );
    assert!(block_on(flares.shares().open(&person("bob"), &id(1), None)).is_ok());
}

#[test]
fn a_stored_team_grant_that_records_no_directory_id_opens_nothing_and_shows_dormant() {
    let grants = Forgetful::default();
    let forget = Arc::clone(&grants.forget);
    let teams = block_on(DocumentTeams::load(Fixed, IdentityKind::Email)).unwrap();
    let flares = service(grants, teams);
    let at = Timestamp::from_secs(5);
    block_on(flares.share(&person("alice"), flare(1, vec![design()]), at)).unwrap();
    assert!(block_on(flares.shares().open(&person("bob"), &id(1), None)).is_ok());
    forget.store(true, Ordering::SeqCst);
    let opened = block_on(flares.shares().open(&person("bob"), &id(1), None));
    assert_eq!(opened.err(), Some(ShareError::NotFound));
    let listed = block_on(flares.shares().listed_grants(&person("alice"), &id(1))).unwrap();
    assert_eq!(listed.len(), 1);
    assert!(listed[0].dormant);
    let shared = block_on(flares.shares().shared_with_me(&person("bob"), false)).unwrap();
    assert!(shared.items().is_empty());
}

/// design, `g-design`, with alice and bob.
const DESIGN: &[u8] = br#"{"teams": {"design": {"id": "g-design", "members": ["alice@example.com", "bob@example.com"]}}}"#;
/// No design; ops with alice.
const NO_DESIGN: &[u8] =
    br#"{"teams": {"ops": {"id": "g-ops", "members": ["alice@example.com"]}}}"#;

#[test]
fn granting_a_team_whose_grant_is_dormant_because_the_team_is_missing_answers_team_not_found() {
    let written = Written(Arc::new(Mutex::new(DESIGN)));
    let base = Moment::now();
    let seconds = Arc::new(AtomicU64::new(0));
    let clock = Arc::clone(&seconds);
    let teams = block_on(DocumentTeams::load(written.clone(), IdentityKind::Email))
        .unwrap()
        .with_clock(move || base + Duration::from_secs(clock.load(Ordering::SeqCst)));
    let flares = service(MemoryGrantStore::new(), teams);
    let at = Timestamp::from_secs(5);
    block_on(flares.share(&person("alice"), flare(1, vec![design()]), at)).unwrap();
    *flare_core::lock::recovered(&written.0) = NO_DESIGN;
    seconds.store(61, Ordering::SeqCst);
    let listed = block_on(flares.shares().listed_grants(&person("alice"), &id(1))).unwrap();
    assert!(listed[0].dormant);
    let granted = block_on(flares.grant_all(&person("alice"), &id(1), &[], &[design()], &[], at));
    assert!(
        matches!(granted, Err(FlareError::Share(ShareError::TeamNotFound(_)))),
        "{granted:?}"
    );
    let listed = block_on(flares.shares().listed_grants(&person("alice"), &id(1))).unwrap();
    assert_eq!(listed.len(), 1, "the dormant grant is kept");
    assert!(listed[0].dormant);
}

#[test]
fn granting_a_team_again_after_a_grant_that_recorded_no_id_records_the_id_and_opens() {
    let grants = Forgetful::default();
    let blank = Arc::clone(&grants.blank);
    blank.store(true, Ordering::SeqCst);
    let teams = block_on(DocumentTeams::load(Fixed, IdentityKind::Email)).unwrap();
    let flares = service(grants, teams);
    let at = Timestamp::from_secs(5);
    block_on(flares.share(&person("alice"), flare(1, vec![design()]), at)).unwrap();
    let opened = block_on(flares.shares().open(&person("bob"), &id(1), None));
    assert_eq!(opened.err(), Some(ShareError::NotFound));
    blank.store(false, Ordering::SeqCst);
    let granted =
        block_on(flares.grant_all(&person("alice"), &id(1), &[], &[design()], &[], at)).unwrap();
    assert_eq!(granted.groups, vec![design()]);
    assert!(block_on(flares.shares().open(&person("bob"), &id(1), None)).is_ok());
    let listed = block_on(flares.shares().listed_grants(&person("alice"), &id(1))).unwrap();
    assert_eq!(
        listed[0].grant.team_id(),
        Some(&DirectoryTeamId::try_from("g-design").unwrap())
    );
    assert!(!listed[0].dormant);
}
