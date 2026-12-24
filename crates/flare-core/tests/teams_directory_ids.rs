//! Shares granted to a directory team, whose teams document gives each
//! team its directory id: a grant records the id it saw, a grant whose
//! team's id changed while it was written removes itself, and a stored
//! grant that records no id opens nothing.
#![cfg(test)]

use flare_core::contract::block_on;
use flare_core::memory::{
    MemoryCommentStore, MemoryCursorStore, MemoryGrantStore, MemoryResponseStore, MemorySequence,
    MemoryShareStore,
};
use flare_core::{
    Admission, AllAdmitted, DirectoryTeamId, DocumentTeams, DocumentText, DocumentUnreadable,
    Flares, Grant, GrantRevoke, GrantStore, GrantStoreError, GrantWrite, Group, IdentityKind,
    ListKey, Listing, MailDomain, NewFlare, Person, Principal, PrincipalId, ShareContent,
    ShareError, ShareId, ShareTitle, TeamName, Teams, TeamsDocument, TeamsError, Timestamp,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// A teams document in which design, directory id `g-design`, has alice
/// and bob.
struct Fixed;

impl TeamsDocument for Fixed {
    async fn read(&self) -> Result<Vec<u8>, DocumentUnreadable> {
        Ok(br#"{"teams": {"design": {"id": "g-design", "members": ["alice@example.com", "bob@example.com"]}}}"#.to_vec())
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
}

impl Forgetful {
    fn seen(&self, grant: Grant) -> Grant {
        if self.forget.load(Ordering::SeqCst) {
            grant.with_team_id(None)
        } else {
            grant
        }
    }
}

impl GrantStore for Forgetful {
    async fn grant(&self, write: GrantWrite) -> Result<Grant, GrantStoreError> {
        self.inner.grant(write).await
    }

    async fn revoke(&self, revoke: GrantRevoke) -> Result<(), GrantStoreError> {
        self.inner.revoke(revoke).await
    }

    async fn get(
        &self,
        share: &ShareId,
        grantee: &PrincipalId,
    ) -> Result<Option<Grant>, GrantStoreError> {
        Ok(self.inner.get(share, grantee).await?.map(|g| self.seen(g)))
    }

    async fn of_share(&self, share: &ShareId) -> Result<Vec<Grant>, GrantStoreError> {
        let grants = self.inner.of_share(share).await?;
        Ok(grants.into_iter().map(|grant| self.seen(grant)).collect())
    }

    async fn granted_page(
        &self,
        grantee: &PrincipalId,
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
    let teams = flares.shares().teams();
    teams
        .shift_at
        .store(teams.reads.load(Ordering::SeqCst) + 2, Ordering::SeqCst);
    let refused = block_on(
        flares
            .shares()
            .grant_group(&person("alice"), &id(1), &design(), at),
    );
    assert_eq!(refused.err(), Some(ShareError::TeamNotFound));
    let listed = block_on(flares.shares().listed_grants(&person("alice"), &id(1))).unwrap();
    assert!(listed.is_empty(), "{listed:?}");
    let opened = block_on(flares.shares().open(&person("bob"), &id(1), None));
    assert_eq!(opened.err(), Some(ShareError::NotFound));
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
