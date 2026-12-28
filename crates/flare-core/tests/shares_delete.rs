//! Deleting a share through the `Shares` service over the in-memory
//! stores: only the owner may begin a delete, the owner may continue one
//! that stopped, and a finished delete removes the share and its files.
#![cfg(test)]

use flare_core::contract::block_on;
use flare_core::memory::{
    MemoryAccessRequests, MemoryCommentStore, MemoryFileStore, MemoryGrantStore,
    MemoryResponseStore, MemorySeenStore, MemoryShareDeletes, MemoryShareStore,
};
use flare_core::{
    Admission, DeleteStep, DocumentText, Email, FileBytes, FileId, FileStore, Group, IdentityKind,
    Marked, MediaType, NewFile, Person, Principal, PrincipalId, Role, ShareContent, ShareDeletes,
    ShareDeletesError, ShareError, ShareId, ShareTitle, Shares, Stopped, Timestamp, Username,
    finish_delete,
};

type Memory = Shares<MemoryShareStore, MemoryGrantStore>;

/// The service, the deletes over its stores and a file store.
struct Site {
    shares: Memory,
    deletes: MemoryShareDeletes,
    files: MemoryFileStore,
}

fn person(address: &str) -> Principal {
    Principal::with_person(
        PrincipalId::try_from(address).unwrap(),
        Person::try_from(address).unwrap(),
        None,
    )
}

fn alice() -> Principal {
    person("alice@example.com")
}

fn id(byte: u8) -> ShareId {
    ShareId::from_random([byte; 16])
}

fn at(seconds: u64) -> Timestamp {
    Timestamp::from_secs(seconds)
}

fn file(share: &ShareId, byte: u8) -> NewFile {
    NewFile::new(
        share.clone(),
        FileId::from_random([byte; 16]),
        MediaType::try_from("image/png").unwrap(),
        FileBytes::try_from(vec![byte; 4]).unwrap(),
    )
}

/// A site in which alice owns share 1, with a file, and grants it to bob
/// as an admin and to carol as a reader, and owns share 2 with a file.
fn site() -> Site {
    let share_store = MemoryShareStore::new();
    let grants = MemoryGrantStore::new();
    let deletes = MemoryShareDeletes::new(
        &share_store,
        &grants,
        &MemoryCommentStore::new(),
        &MemoryAccessRequests::new(),
        &MemoryResponseStore::new(),
        &MemorySeenStore::new(),
    );
    let shares = Shares::new(share_store, grants);
    let files = MemoryFileStore::new();
    let content = ShareContent::Document(DocumentText::try_from("# One\n").unwrap());
    let title = ShareTitle::try_from("Notes").unwrap();
    for share in [id(1), id(2)] {
        block_on(shares.create(
            &alice(),
            share.clone(),
            title.clone(),
            content.clone(),
            at(1),
        ))
        .unwrap();
        block_on(files.put(file(&share, share.as_str().as_bytes()[0]))).unwrap();
    }
    for (grantee, role) in [
        ("bob@example.com", Role::Admin),
        ("carol@example.com", Role::Reader),
    ] {
        let grantee = Person::try_from(grantee).unwrap();
        block_on(shares.grant(&alice(), &id(1), &grantee, role, at(2))).unwrap();
    }
    Site {
        shares,
        deletes,
        files,
    }
}

impl Site {
    fn begin(&self, who: &Principal, share: u8) -> Result<Marked, ShareError> {
        block_on(
            self.shares
                .begin_delete(&self.deletes, who, &id(share), at(10)),
        )
    }

    fn marked(&self, share: u8) -> Option<Marked> {
        block_on(self.deletes.marked(&id(share))).unwrap()
    }
}

#[test]
fn the_owner_begins_a_delete_and_its_finish_removes_the_share_and_its_files() {
    let site = site();
    let mark = site.begin(&alice(), 1).unwrap();
    assert_eq!(mark.owner().as_str(), "alice@example.com");
    let deleted = block_on(finish_delete(&site.deletes, &site.files, &mark)).unwrap();
    assert_eq!(deleted.files, 1);
    // Its two grants, its one version, and the share and its mark.
    assert_eq!(deleted.items, 5);
    let read = block_on(site.shares.open(&alice(), &id(1), None));
    assert_eq!(read.unwrap_err(), ShareError::NotFound);
    assert_eq!(site.marked(1), None);
    let page = block_on(site.files.list(None, 10)).unwrap();
    let left: Vec<&ShareId> = page.files.iter().map(|file| file.share()).collect();
    assert_eq!(left, vec![&id(2)]);
    assert!(block_on(site.shares.open(&alice(), &id(2), None)).is_ok());
}

#[test]
fn an_admin_a_reader_and_a_stranger_get_not_found_and_nothing_is_marked() {
    let site = site();
    for who in ["bob@example.com", "carol@example.com", "dan@example.com"] {
        assert_eq!(
            site.begin(&person(who), 1),
            Err(ShareError::NotFound),
            "{who}"
        );
    }
    assert_eq!(site.marked(1), None);
    assert!(block_on(site.shares.open(&person("carol@example.com"), &id(1), None)).is_ok());
}

#[test]
fn a_reader_through_everyone_and_the_owner_signed_in_by_username_get_refused() {
    let share_store = MemoryShareStore::new();
    let deletes = MemoryShareDeletes::new(
        &share_store,
        &MemoryGrantStore::new(),
        &MemoryCommentStore::new(),
        &MemoryAccessRequests::new(),
        &MemoryResponseStore::new(),
        &MemorySeenStore::new(),
    );
    let shares =
        Shares::new(share_store, MemoryGrantStore::new()).admitting(Admission::Listed, false);
    let content = ShareContent::Document(DocumentText::try_from("# One\n").unwrap());
    let title = ShareTitle::try_from("Notes").unwrap();
    block_on(shares.create(&alice(), id(1), title, content, at(1))).unwrap();
    block_on(shares.grant_group(&alice(), &id(1), &Group::Everyone, at(2))).unwrap();
    let dan = person("dan@example.com");
    assert!(block_on(shares.open(&dan, &id(1), None)).is_ok());
    let begun = block_on(shares.begin_delete(&deletes, &dan, &id(1), at(10)));
    assert_eq!(begun, Err(ShareError::NotFound));
    // Alice signed in by username, on a site that decides by address.
    let by_username = Principal::with_person(
        PrincipalId::try_from("alice").unwrap(),
        Person::Username(Username::try_from("alice").unwrap()),
        Some(Email::try_from("alice@example.com").unwrap()),
    );
    let begun = block_on(shares.begin_delete(&deletes, &by_username, &id(1), at(10)));
    assert_eq!(begun, Err(ShareError::NoPerson(IdentityKind::Email)));
    assert_eq!(block_on(deletes.marked(&id(1))).unwrap(), None);
}

#[test]
fn the_owner_continues_a_stopped_delete_and_anyone_else_gets_not_found() {
    let site = site();
    let first = site.begin(&alice(), 1).unwrap();
    let again = block_on(
        site.shares
            .begin_delete(&site.deletes, &alice(), &id(1), at(99)),
    );
    assert_eq!(again.unwrap(), first);
    assert_eq!(first.started(), at(10));
    for who in ["bob@example.com", "carol@example.com", "dan@example.com"] {
        assert_eq!(
            site.begin(&person(who), 1),
            Err(ShareError::NotFound),
            "{who}"
        );
    }
}

#[test]
fn a_delete_of_a_missing_share_is_not_found() {
    let site = site();
    assert_eq!(site.begin(&alice(), 9), Err(ShareError::NotFound));
}

#[test]
fn the_usage_counts_leave_out_a_marked_share() {
    use flare_core::contract::usage_counts::weeks;
    use flare_core::memory::{MemoryTeamStore, MemoryUsage};
    use flare_core::{Budget, UsageCounts};
    let share_store = MemoryShareStore::new();
    let grants = MemoryGrantStore::new();
    let comments = MemoryCommentStore::new();
    let responses = MemoryResponseStore::new();
    let deletes = MemoryShareDeletes::new(
        &share_store,
        &grants,
        &comments,
        &MemoryAccessRequests::new(),
        &responses,
        &MemorySeenStore::new(),
    );
    let usage = MemoryUsage::new(
        &share_store,
        &grants,
        &comments,
        &responses,
        &MemoryTeamStore::new(),
    );
    let shares = Shares::new(share_store, grants).admitting(Admission::Listed, false);
    let content = ShareContent::Document(DocumentText::try_from("# One\n").unwrap());
    let title = ShareTitle::try_from("Notes").unwrap();
    for share in [id(1), id(2)] {
        block_on(shares.create(&alice(), share, title.clone(), content.clone(), at(1))).unwrap();
    }
    block_on(shares.grant_group(&alice(), &id(1), &Group::Everyone, at(2))).unwrap();
    let budget = || {
        Budget::new(
            crumbkit_clock::now() + std::time::Duration::from_secs(60),
            1_000,
        )
    };
    let before = block_on(usage.count(&weeks(), &budget())).unwrap();
    block_on(shares.begin_delete(&deletes, &alice(), &id(1), at(10))).unwrap();
    let after = block_on(usage.count(&weeks(), &budget())).unwrap();
    assert_eq!((before.documents, after.documents), (2, 1));
    assert_eq!((before.versions, after.versions), (2, 1));
    assert_eq!((before.everyone, after.everyone), (1, 0));
}

/// Deletes that stop answering at one step.
#[derive(Debug)]
struct StopsAt(MemoryShareDeletes, DeleteStep);

impl ShareDeletes for StopsAt {
    async fn mark(&self, share: &ShareId, now: Timestamp) -> Result<Marked, ShareDeletesError> {
        self.0.mark(share, now).await
    }

    async fn marked(&self, share: &ShareId) -> Result<Option<Marked>, ShareDeletesError> {
        self.0.marked(share).await
    }

    async fn stopped(&self, before: Timestamp) -> Result<Stopped, ShareDeletesError> {
        self.0.stopped(before).await
    }

    async fn remove(&self, mark: &Marked, step: DeleteStep) -> Result<u64, ShareDeletesError> {
        if step == self.1 {
            return Err(ShareDeletesError::Unavailable);
        }
        self.0.remove(mark, step).await
    }
}

#[test]
fn a_store_that_stops_answering_leaves_the_share_marked_and_unreadable() {
    let site = site();
    let mark = site.begin(&alice(), 1).unwrap();
    let stopping = StopsAt(site.deletes.clone(), DeleteStep::Comments);
    let finished = block_on(finish_delete(&stopping, &site.files, &mark));
    assert_eq!(finished, Err(ShareError::Unavailable));
    assert_eq!(site.marked(1), Some(mark.clone()));
    let read = block_on(site.shares.open(&person("carol@example.com"), &id(1), None));
    assert_eq!(read.unwrap_err(), ShareError::NotFound);
    block_on(finish_delete(&site.deletes, &site.files, &mark)).unwrap();
    assert_eq!(site.marked(1), None);
}

#[test]
fn a_marks_debug_text_names_the_share_and_not_the_owner() {
    let site = site();
    let mark = site.begin(&alice(), 1).unwrap();
    let text = format!("{mark:?}");
    assert!(text.contains(id(1).as_str()), "{text}");
    assert!(!text.contains("alice"), "{text}");
}

/// Teams in which design holds alice and erin.
struct Design;

fn designers() -> Vec<Person> {
    ["alice@example.com", "erin@example.com"]
        .map(|address| Person::try_from(address).unwrap())
        .to_vec()
}

impl flare_core::Teams for Design {
    async fn teams_of(
        &self,
        person: &Person,
    ) -> Result<Vec<flare_core::TeamName>, flare_core::TeamsError> {
        Ok(if designers().contains(person) {
            vec![design()]
        } else {
            Vec::new()
        })
    }

    async fn exists(&self, team: &flare_core::TeamName) -> Result<bool, flare_core::TeamsError> {
        Ok(*team == design())
    }

    async fn members(
        &self,
        _team: &flare_core::TeamName,
    ) -> Result<Vec<Person>, flare_core::TeamsError> {
        Ok(designers())
    }
}

fn design() -> flare_core::TeamName {
    flare_core::TeamName::try_from("design").unwrap()
}

#[test]
fn a_member_of_a_team_that_holds_a_grant_gets_not_found() {
    let share_store = MemoryShareStore::new();
    let grants = MemoryGrantStore::new();
    let deletes = MemoryShareDeletes::new(
        &share_store,
        &grants,
        &MemoryCommentStore::new(),
        &MemoryAccessRequests::new(),
        &MemoryResponseStore::new(),
        &MemorySeenStore::new(),
    );
    let shares = Shares::new(share_store, grants).with_teams(Design);
    let content = ShareContent::Document(DocumentText::try_from("# One\n").unwrap());
    let title = ShareTitle::try_from("Notes").unwrap();
    block_on(shares.create(&alice(), id(1), title, content, at(1))).unwrap();
    let team = Group::Team(design());
    block_on(shares.grant_group(&alice(), &id(1), &team, at(2))).unwrap();
    let erin = person("erin@example.com");
    assert!(block_on(shares.open(&erin, &id(1), None)).is_ok());
    let begun = block_on(shares.begin_delete(&deletes, &erin, &id(1), at(10)));
    assert_eq!(begun, Err(ShareError::NotFound));
    assert_eq!(block_on(deletes.marked(&id(1))).unwrap(), None);
}
