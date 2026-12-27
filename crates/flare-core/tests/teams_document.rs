//! `DocumentTeams`: a deployment's read-only teams, read from a document
//! that its own sync job writes. Who lists and shows them, what each change
//! answers, which documents are refused, and when the document is read
//! again.
#![cfg(test)]

use flare_core::clock::Moment;
use flare_core::contract::block_on;
use flare_core::{
    DOCUMENT_MAX_AGE, DirectoryTeamId, DocumentRefused, DocumentTeams, DocumentUnreadable,
    EntryProblem, IdentityKind, MAX_DIRECTORY_MEMBERS, MAX_DIRECTORY_TEAMS, MAX_DOCUMENT_BYTES,
    MAX_TEAMS_JOINED, ManagedBy, Person, TeamName, Teams, TeamsDocument, TeamsError, Timestamp,
};
use serde_json::{Value, json};
use std::future::Future as _;
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant, SystemTime};

/// What the next read of a [`Sync`] answers: the bytes, or why it fails.
type Next = Option<Result<Vec<u8>, String>>;

/// A document whose bytes a test sets, and which counts its reads.
#[derive(Clone, Default)]
struct Sync {
    held: Arc<Mutex<Next>>,
    reads: Arc<Mutex<usize>>,
}

impl Sync {
    fn holding(document: &Value) -> Self {
        let sync = Self::default();
        sync.write(document);
        sync
    }

    fn write(&self, document: &Value) {
        self.write_bytes(serde_json::to_vec(document).unwrap());
    }

    fn write_bytes(&self, bytes: Vec<u8>) {
        *flare_core::lock::recovered(&self.held) = Some(Ok(bytes));
    }

    fn fail(&self, reason: &str) {
        *flare_core::lock::recovered(&self.held) = Some(Err(reason.to_owned()));
    }

    fn reads(&self) -> usize {
        *flare_core::lock::recovered(&self.reads)
    }
}

impl TeamsDocument for Sync {
    async fn read(&self) -> Result<Vec<u8>, DocumentUnreadable> {
        *flare_core::lock::recovered(&self.reads) += 1;
        match flare_core::lock::recovered(&self.held).clone() {
            Some(Ok(bytes)) => Ok(bytes),
            Some(Err(reason)) => Err(DocumentUnreadable::new(reason)),
            None => Err(DocumentUnreadable::new("no document")),
        }
    }
}

/// A [`Sync`] whose reads wait until the test opens its gate.
#[derive(Clone, Default)]
struct Slow {
    sync: Sync,
    gate: Arc<Mutex<Gate>>,
}

/// Whether a [`Slow`] read may finish, and the read that waits for it.
#[derive(Default)]
struct Gate {
    shut: bool,
    waiting: Option<Waker>,
}

impl Slow {
    fn shut(&self) {
        flare_core::lock::recovered(&self.gate).shut = true;
    }

    fn open(&self) {
        let mut gate = flare_core::lock::recovered(&self.gate);
        gate.shut = false;
        if let Some(waker) = gate.waiting.take() {
            waker.wake();
        }
    }
}

impl TeamsDocument for Slow {
    async fn read(&self) -> Result<Vec<u8>, DocumentUnreadable> {
        let read = self.sync.read().await;
        std::future::poll_fn(|context| {
            let mut gate = flare_core::lock::recovered(&self.gate);
            if gate.shut {
                gate.waiting = Some(context.waker().clone());
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
        .await;
        read
    }
}

/// A clock that a test moves: its monotonic time and its wall-clock time.
#[derive(Clone)]
struct Clock(Arc<Mutex<(Instant, SystemTime)>>);

impl Clock {
    fn new() -> Self {
        Self(Arc::new(Mutex::new((
            flare_core::clock::instant(),
            flare_core::clock::wall(),
        ))))
    }

    /// Moves both times forward by `by`.
    fn advance(&self, by: Duration) {
        let mut now = flare_core::lock::recovered(&self.0);
        now.0 += by;
        now.1 += by;
    }

    /// Moves the wall-clock time forward by `by` and leaves the monotonic
    /// time, as when a platform freezes the process or the host sleeps.
    fn suspend(&self, by: Duration) {
        flare_core::lock::recovered(&self.0).1 += by;
    }

    /// Moves the wall-clock time back by `by`, as when the system clock is
    /// set back.
    fn step_back(&self, by: Duration) {
        flare_core::lock::recovered(&self.0).1 -= by;
    }

    fn reader(&self) -> impl Fn() -> Moment + Send + std::marker::Sync + 'static + use<> {
        let held = Arc::clone(&self.0);
        move || {
            let (instant, wall) = *flare_core::lock::recovered(&held);
            Moment::new(instant, wall)
        }
    }
}

fn email(text: &str) -> Person {
    Person::try_from(text).unwrap()
}

fn team(name: &str) -> TeamName {
    TeamName::try_from(name).unwrap()
}

/// One team's entry in a teams document: its directory id and members.
fn entry(id: &str, members: &[&str]) -> Value {
    json!({"id": id, "members": members})
}

fn design() -> Value {
    json!({"teams": {
        "design": entry("g-design", &["bo@example.com", "ana@example.com"]),
        "ops": entry("g-ops", &["ana@example.com"]),
        "sales": entry("g-sales", &["cy@example.com"]),
    }})
}

/// A document in which design has ana alone.
fn design_of_ana() -> Value {
    json!({"teams": {"design": entry("g-design", &["ana@example.com"])}})
}

fn directory_id(text: &str) -> DirectoryTeamId {
    DirectoryTeamId::try_from(text).unwrap()
}

fn loaded(document: &Value) -> (DocumentTeams<Sync>, Sync) {
    let sync = Sync::holding(document);
    let teams = block_on(DocumentTeams::load(sync.clone(), IdentityKind::Email)).unwrap();
    (teams, sync)
}

fn refused(document: &[u8]) -> DocumentRefused {
    let sync = Sync::default();
    sync.write_bytes(document.to_vec());
    block_on(DocumentTeams::load(sync, IdentityKind::Email)).unwrap_err()
}

#[test]
fn a_member_lists_their_directory_teams_in_name_order_with_no_owner() {
    let (teams, _) = loaded(&design());
    let listed = block_on(teams.list(&email("ana@example.com"))).unwrap();
    let names: Vec<&str> = listed.iter().map(|team| team.name().as_str()).collect();
    assert_eq!(names, ["design", "ops"]);
    assert_eq!(listed[0].owner(), None);
    assert_eq!(listed[0].created(), None);
    assert_eq!(listed[0].managed_by(), &ManagedBy::Directory);
    assert_eq!(listed[0].members(), 2);
    assert!(
        block_on(teams.list(&email("dee@example.com")))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_member_sees_the_members_in_address_order_and_anyone_else_gets_not_found() {
    let (teams, _) = loaded(&design());
    let (shown, members) = block_on(teams.show(&email("bo@example.com"), &team("design"))).unwrap();
    assert_eq!(shown.name(), &team("design"));
    assert_eq!(shown.owner(), None);
    assert_eq!(
        members,
        vec![email("ana@example.com"), email("bo@example.com")]
    );
    let outsider = block_on(teams.show(&email("cy@example.com"), &team("design")));
    assert_eq!(outsider.err(), Some(TeamsError::NotFound));
    let missing = block_on(teams.show(&email("ana@example.com"), &team("legal")));
    assert_eq!(missing.err(), Some(TeamsError::NotFound));
}

#[test]
fn the_reads_agree_with_the_document() {
    let (teams, _) = loaded(&design());
    assert!(!teams.manages());
    assert_eq!(
        block_on(teams.teams_of(&email("ana@example.com"))).unwrap(),
        vec![team("design"), team("ops")]
    );
    assert!(block_on(teams.exists(&team("sales"))).unwrap());
    assert!(!block_on(teams.exists(&team("legal"))).unwrap());
    assert_eq!(
        block_on(teams.members(&team("legal"))).err(),
        Some(TeamsError::NotFound)
    );
}

#[test]
fn every_change_answers_managed_elsewhere_and_the_teams_stay_as_the_document_says() {
    let (teams, _) = loaded(&design());
    let ana = email("ana@example.com");
    let dee = email("dee@example.com");
    let design = team("design");
    assert_eq!(
        block_on(teams.create(&dee, team("legal"), Timestamp::from_secs(1))).err(),
        Some(TeamsError::ManagedElsewhere)
    );
    assert_eq!(
        block_on(teams.add(&ana, &design, &dee)),
        Err(TeamsError::ManagedElsewhere)
    );
    assert_eq!(
        block_on(teams.remove(&ana, &design, &ana)),
        Err(TeamsError::ManagedElsewhere)
    );
    assert_eq!(
        block_on(teams.transfer(&ana, &design, &dee)).err(),
        Some(TeamsError::ManagedElsewhere)
    );
    assert_eq!(
        block_on(teams.delete(&ana, &design)),
        Err(TeamsError::ManagedElsewhere)
    );
    assert_eq!(
        block_on(teams.finish_delete(&ana, &design)),
        Err(TeamsError::ManagedElsewhere)
    );
    assert_eq!(block_on(teams.members(&design)).unwrap().len(), 2);
    assert!(!block_on(teams.exists(&team("legal"))).unwrap());
}

#[test]
fn a_username_deployment_reads_usernames_and_refuses_an_address() {
    let sync = Sync::holding(&json!({"teams": {"design": entry("g-design", &["ana", "bo"])}}));
    let teams = block_on(DocumentTeams::load(sync, IdentityKind::Username)).unwrap();
    let ana = IdentityKind::Username.person("ana").unwrap();
    assert_eq!(
        block_on(teams.teams_of(&ana)).unwrap(),
        vec![team("design")]
    );
    let mixed =
        Sync::holding(&json!({"teams": {"design": entry("g-design", &["ana", "bo@example.com"])}}));
    let refusal = block_on(DocumentTeams::load(mixed, IdentityKind::Username)).unwrap_err();
    assert_eq!(
        refusal,
        DocumentRefused::Member {
            team: team("design"),
            position: 2
        }
    );
    assert!(!refusal.to_string().contains("bo@"), "{refusal}");
}

#[test]
fn a_document_that_is_not_the_teams_shape_is_refused_without_repeating_its_text() {
    assert!(matches!(
        refused(b"{\"teams\": "),
        DocumentRefused::Malformed { .. }
    ));
    let wrong = refused(br#"{"teams": {"design": "ana@example.com"}}"#);
    assert_eq!(
        wrong,
        DocumentRefused::Entry {
            team: team("design"),
            problem: EntryProblem::NotAnObject
        }
    );
    assert!(!wrong.to_string().contains("ana@"), "{wrong}");
    let extra = refused(br#"{"teams": {}, "owners": {}}"#);
    assert!(matches!(extra, DocumentRefused::Malformed { .. }));
    assert_eq!(
        refused(br#"{"teams": {"design": {"id": "g", "members": ["not an address"]}}}"#),
        DocumentRefused::Member {
            team: team("design"),
            position: 1
        }
    );
    assert_eq!(
        refused(br#"{"teams": {"ana@example.com": {"id": "g", "members": []}}}"#),
        DocumentRefused::TeamName { position: 1 }
    );
}

#[test]
fn a_document_over_its_byte_limit_is_refused() {
    let padding = "x".repeat(MAX_DOCUMENT_BYTES);
    let big = format!("{{\"teams\": {{}}, \"pad\": \"{padding}\"}}");
    assert_eq!(refused(big.as_bytes()), DocumentRefused::TooLarge);
}

#[test]
fn a_document_with_too_many_teams_is_refused_and_one_at_the_limit_is_read() {
    let names = |count: usize| -> Value {
        let teams: serde_json::Map<String, Value> = (0..count)
            .map(|index| (format!("t{index}"), json!(["ana@example.com"])))
            .collect();
        // One person in every team would pass the joined limit, so each
        // team gets a member of its own.
        let teams: serde_json::Map<String, Value> = teams
            .into_iter()
            .enumerate()
            .map(|(index, (name, _))| {
                let member = format!("p{index}@example.com");
                (name, entry(&format!("g{index}"), &[member.as_str()]))
            })
            .collect();
        json!({ "teams": teams })
    };
    let at_limit = Sync::holding(&names(MAX_DIRECTORY_TEAMS));
    assert!(block_on(DocumentTeams::load(at_limit, IdentityKind::Email)).is_ok());
    let over = serde_json::to_vec(&names(MAX_DIRECTORY_TEAMS + 1)).unwrap();
    assert_eq!(refused(&over), DocumentRefused::TooManyTeams);
}

#[test]
fn a_team_with_too_many_members_is_refused_and_one_at_the_limit_is_read() {
    let members =
        |count: usize| -> Vec<String> { (0..count).map(|i| format!("p{i}@example.com")).collect() };
    let big = |count: usize| json!({"teams": {"big": {"id": "g-big", "members": members(count)}}});
    let at_limit = Sync::holding(&big(MAX_DIRECTORY_MEMBERS));
    assert!(block_on(DocumentTeams::load(at_limit, IdentityKind::Email)).is_ok());
    let over = serde_json::to_vec(&big(MAX_DIRECTORY_MEMBERS + 1)).unwrap();
    assert_eq!(
        refused(&over),
        DocumentRefused::TooManyMembers { team: team("big") }
    );
}

#[test]
fn a_person_in_too_many_teams_is_refused_naming_the_team_and_position_and_never_the_address() {
    let teams = |count: usize| -> Value {
        let teams: serde_json::Map<String, Value> = (0..count)
            .map(|index| {
                (
                    format!("t{index:02}"),
                    entry(
                        &format!("g{index:02}"),
                        &["bo@example.com", "ana@example.com"],
                    ),
                )
            })
            .collect();
        json!({ "teams": teams })
    };
    let at_limit = Sync::holding(&teams(MAX_TEAMS_JOINED));
    assert!(block_on(DocumentTeams::load(at_limit, IdentityKind::Email)).is_ok());
    let refusal = refused(&serde_json::to_vec(&teams(MAX_TEAMS_JOINED + 1)).unwrap());
    assert_eq!(
        refusal,
        DocumentRefused::TooManyJoined {
            team: team(&format!("t{MAX_TEAMS_JOINED:02}")),
            position: 1
        }
    );
    let text = refusal.to_string();
    assert!(text.contains("t32") && text.contains('1'), "{text}");
    assert!(!text.contains("example.com"), "{text}");
}

#[test]
fn an_unreadable_document_is_refused_at_load() {
    let sync = Sync::default();
    sync.fail("the file does not exist");
    let refusal = block_on(DocumentTeams::load(sync, IdentityKind::Email)).unwrap_err();
    assert_eq!(
        refusal,
        DocumentRefused::Unreadable(DocumentUnreadable::new("the file does not exist"))
    );
}

#[test]
fn a_copy_younger_than_the_max_age_is_kept_and_an_older_one_is_read_again() {
    let (teams, sync) = loaded(&design());
    let clock = Clock::new();
    let teams = teams.with_clock(clock.reader());
    let reads = sync.reads();
    sync.write(&design_of_ana());
    clock.advance(DOCUMENT_MAX_AGE - Duration::from_secs(1));
    assert_eq!(block_on(teams.members(&team("design"))).unwrap().len(), 2);
    assert_eq!(sync.reads(), reads);
    clock.advance(Duration::from_secs(1));
    assert_eq!(block_on(teams.members(&team("design"))).unwrap().len(), 1);
    assert_eq!(sync.reads(), reads + 1);
    assert_eq!(block_on(teams.members(&team("design"))).unwrap().len(), 1);
    assert_eq!(sync.reads(), reads + 1);
}

#[test]
fn a_copy_is_read_again_on_the_first_call_after_the_wall_clock_moved_while_the_monotonic_clock_stood_still()
 {
    let (teams, sync) = loaded(&design());
    let clock = Clock::new();
    let teams = teams.with_clock(clock.reader());
    let reads = sync.reads();
    sync.write(&design_of_ana());
    clock.suspend(Duration::from_secs(6 * 60 * 60));
    assert_eq!(block_on(teams.members(&team("design"))).unwrap().len(), 1);
    assert_eq!(sync.reads(), reads + 1);
}

#[test]
fn a_wall_clock_set_back_still_lets_the_copy_age_by_the_monotonic_time() {
    let (teams, sync) = loaded(&design());
    let clock = Clock::new();
    let teams = teams.with_clock(clock.reader());
    let reads = sync.reads();
    sync.write(&design_of_ana());
    clock.step_back(Duration::from_secs(60 * 60));
    clock.advance(DOCUMENT_MAX_AGE - Duration::from_secs(1));
    assert_eq!(block_on(teams.members(&team("design"))).unwrap().len(), 2);
    assert_eq!(sync.reads(), reads);
    clock.advance(Duration::from_secs(1));
    assert_eq!(block_on(teams.members(&team("design"))).unwrap().len(), 1);
    assert_eq!(sync.reads(), reads + 1);
}

#[test]
fn a_refused_reread_keeps_the_last_good_copy_and_reports_why() {
    let (teams, sync) = loaded(&design());
    let clock = Clock::new();
    let seen: Arc<Mutex<Vec<DocumentRefused>>> = Arc::default();
    let report = Arc::clone(&seen);
    let teams = teams
        .with_clock(clock.reader())
        .on_refused(move |refusal: &DocumentRefused| {
            flare_core::lock::recovered(&report).push(refusal.clone())
        });
    sync.write_bytes(b"{".to_vec());
    clock.advance(DOCUMENT_MAX_AGE);
    assert_eq!(block_on(teams.members(&team("design"))).unwrap().len(), 2);
    assert!(matches!(
        flare_core::lock::recovered(&seen).as_slice(),
        [DocumentRefused::Malformed { .. }]
    ));
    sync.fail("access denied");
    clock.advance(DOCUMENT_MAX_AGE);
    assert_eq!(block_on(teams.members(&team("design"))).unwrap().len(), 2);
    assert_eq!(flare_core::lock::recovered(&seen).len(), 2);
    sync.write(&design_of_ana());
    clock.advance(DOCUMENT_MAX_AGE);
    assert_eq!(block_on(teams.members(&team("design"))).unwrap().len(), 1);
}

#[test]
fn a_team_that_leaves_the_document_stops_existing_and_returns_with_its_name() {
    let (teams, sync) = loaded(&design());
    let clock = Clock::new();
    let teams = teams.with_clock(clock.reader());
    sync.write(&json!({"teams": {"ops": entry("g-ops", &["ana@example.com"])}}));
    clock.advance(DOCUMENT_MAX_AGE);
    assert!(!block_on(teams.exists(&team("design"))).unwrap());
    assert_eq!(
        block_on(teams.teams_of(&email("bo@example.com"))).unwrap(),
        Vec::<TeamName>::new()
    );
    sync.write(&design());
    clock.advance(DOCUMENT_MAX_AGE);
    assert!(block_on(teams.exists(&team("design"))).unwrap());
}

#[test]
fn the_debug_output_names_no_member() {
    let (teams, _) = loaded(&design());
    let shown = format!("{teams:?}");
    assert!(!shown.contains("example.com"), "{shown}");
}

#[test]
fn a_document_that_names_one_team_twice_is_refused_as_malformed() {
    let twice = refused(
        br#"{"teams": {"design": {"id": "a", "members": ["ana@example.com"]}, "design": {"id": "b", "members": ["bo@example.com"]}}}"#,
    );
    assert!(
        matches!(twice, DocumentRefused::Malformed { .. }),
        "{twice:?}"
    );
    assert!(!twice.to_string().contains("example.com"), "{twice}");
}

/// Teams over a [`Slow`] document holding [`design`], aged by a clock that
/// a test moves.
fn slow() -> (
    DocumentTeams<Slow, impl Fn() -> Moment + Send + std::marker::Sync>,
    Slow,
    Clock,
) {
    let slow = Slow::default();
    slow.sync.write(&design());
    let clock = Clock::new();
    let teams = block_on(DocumentTeams::load(slow.clone(), IdentityKind::Email))
        .unwrap()
        .with_clock(clock.reader());
    (teams, slow, clock)
}

#[test]
fn a_second_stale_call_during_a_slow_read_answers_from_the_old_copy_without_reading() {
    let (teams, slow, clock) = slow();
    let reads = slow.sync.reads();
    slow.sync.write(&design_of_ana());
    slow.shut();
    clock.advance(DOCUMENT_MAX_AGE);
    let design = team("design");
    let mut first = pin!(teams.members(&design));
    let mut context = Context::from_waker(Waker::noop());
    assert!(first.as_mut().poll(&mut context).is_pending());
    assert_eq!(slow.sync.reads(), reads + 1);
    assert_eq!(block_on(teams.members(&design)).unwrap().len(), 2);
    assert_eq!(block_on(teams.members(&design)).unwrap().len(), 2);
    assert_eq!(slow.sync.reads(), reads + 1);
    slow.open();
    let Poll::Ready(fresh) = first.as_mut().poll(&mut context) else {
        panic!("the read did not finish once the gate opened");
    };
    assert_eq!(fresh.unwrap().len(), 1);
    assert_eq!(block_on(teams.members(&design)).unwrap().len(), 1);
    assert_eq!(slow.sync.reads(), reads + 1);
}

#[test]
fn a_read_whose_call_is_dropped_clears_the_reading_mark_and_the_next_call_reads() {
    let (teams, slow, clock) = slow();
    let reads = slow.sync.reads();
    slow.sync.write(&design_of_ana());
    slow.shut();
    clock.advance(DOCUMENT_MAX_AGE);
    let design = team("design");
    let mut first = Box::pin(teams.members(&design));
    let mut context = Context::from_waker(Waker::noop());
    assert!(first.as_mut().poll(&mut context).is_pending());
    drop(first);
    slow.open();
    assert_eq!(block_on(teams.members(&design)).unwrap().len(), 1);
    assert_eq!(slow.sync.reads(), reads + 2);
}

#[test]
fn each_listed_team_answers_its_directory_id_and_a_team_not_listed_answers_none() {
    let (teams, _) = loaded(&design());
    assert_eq!(
        block_on(teams.directory_id(&team("design"))).unwrap(),
        Some(directory_id("g-design"))
    );
    assert_eq!(
        block_on(teams.directory_id(&team("ops"))).unwrap(),
        Some(directory_id("g-ops"))
    );
    assert_eq!(block_on(teams.directory_id(&team("legal"))).unwrap(), None);
}

#[test]
fn a_team_that_returns_under_another_id_answers_the_new_id() {
    let (teams, sync) = loaded(&design());
    let clock = Clock::new();
    let teams = teams.with_clock(clock.reader());
    sync.write(&json!({"teams": {"design": entry("g-new", &["ana@example.com"])}}));
    clock.advance(DOCUMENT_MAX_AGE);
    assert_eq!(
        block_on(teams.directory_id(&team("design"))).unwrap(),
        Some(directory_id("g-new"))
    );
}

#[test]
fn a_team_in_the_list_form_or_missing_a_key_or_with_another_key_is_refused_naming_the_team() {
    let problem = |document: &[u8]| -> (DocumentRefused, String) {
        let refusal = refused(document);
        let text = refusal.to_string();
        (refusal, text)
    };
    let cases: [(&[u8], EntryProblem); 5] = [
        (
            br#"{"teams": {"design": ["ana@example.com"]}}"#,
            EntryProblem::NotAnObject,
        ),
        (
            br#"{"teams": {"design": {"members": ["ana@example.com"]}}}"#,
            EntryProblem::NoId,
        ),
        (
            br#"{"teams": {"design": {"id": "g"}}}"#,
            EntryProblem::NoMembers,
        ),
        (
            br#"{"teams": {"design": {"id": "g", "members": [], "ana@example.com": 1}}}"#,
            EntryProblem::OtherKey,
        ),
        (
            br#"{"teams": {"design": {"id": "g", "members": "ana@example.com"}}}"#,
            EntryProblem::MembersNotText,
        ),
    ];
    for (document, wanted) in cases {
        let (refusal, text) = problem(document);
        assert_eq!(
            refusal,
            DocumentRefused::Entry {
                team: team("design"),
                problem: wanted
            }
        );
        assert!(text.contains("design"), "{text}");
        assert!(!text.contains("ana@"), "{text}");
    }
    let (teams, _) = loaded(&json!({"teams": {"design": entry("g", &[])}}));
    assert!(block_on(teams.exists(&team("design"))).unwrap());
}

#[test]
fn an_id_of_one_to_128_visible_characters_is_read_and_any_other_is_refused() {
    let longest = "x".repeat(128);
    let (teams, _) = loaded(&json!({"teams": {"design": entry(&longest, &[])}}));
    assert_eq!(
        block_on(teams.directory_id(&team("design"))).unwrap(),
        Some(directory_id(&longest))
    );
    let (teams, _) = loaded(&json!({"teams": {"design": entry("03x8tuzt3hqdv5p", &[])}}));
    assert!(block_on(teams.exists(&team("design"))).unwrap());
    for bad in [
        String::new(),
        "x".repeat(129),
        "a b".to_owned(),
        "é".to_owned(),
    ] {
        let document = json!({"teams": {"design": entry(&bad, &[])}});
        assert_eq!(
            refused(&serde_json::to_vec(&document).unwrap()),
            DocumentRefused::Entry {
                team: team("design"),
                problem: EntryProblem::BadId
            },
            "{bad:?}"
        );
    }
    let numeric = refused(br#"{"teams": {"design": {"id": 7, "members": []}}}"#);
    assert_eq!(
        numeric,
        DocumentRefused::Entry {
            team: team("design"),
            problem: EntryProblem::BadId
        }
    );
}

#[test]
fn two_teams_with_one_id_are_refused_naming_the_second_and_two_ids_are_read() {
    let repeated = json!({"teams": {
        "design": entry("g-1", &["ana@example.com"]),
        "ops": entry("g-1", &["bo@example.com"]),
    }});
    assert_eq!(
        refused(&serde_json::to_vec(&repeated).unwrap()),
        DocumentRefused::Entry {
            team: team("ops"),
            problem: EntryProblem::RepeatedId
        }
    );
    let distinct = json!({"teams": {
        "design": entry("g-1", &["ana@example.com"]),
        "ops": entry("g-2", &["bo@example.com"]),
    }});
    let (teams, _) = loaded(&distinct);
    assert!(block_on(teams.exists(&team("ops"))).unwrap());
}

#[test]
fn an_entry_that_gives_id_or_members_twice_is_refused_without_repeating_its_text() {
    let cases: [&[u8]; 2] = [
        br#"{"teams": {"design": {"id": "g-one", "id": "g-two", "members": ["ana@example.com"]}}}"#,
        br#"{"teams": {"design": {"id": "g-one", "members": ["ana@example.com"], "members": []}}}"#,
    ];
    for document in cases {
        let refusal = refused(document);
        assert_eq!(
            refusal,
            DocumentRefused::Entry {
                team: team("design"),
                problem: EntryProblem::RepeatedKey
            }
        );
        let shown = format!("{refusal} {refusal:?}");
        assert!(!shown.contains("g-one"), "{shown}");
        assert!(!shown.contains("g-two"), "{shown}");
        assert!(!shown.contains("ana@"), "{shown}");
    }
}
