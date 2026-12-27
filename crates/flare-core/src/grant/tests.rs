//! Unit tests of the grant types.

use super::{Grant, GrantRevoke, GrantWrite, Grantee, Granter, Revoker, Role};
use crate::person::PersonId;
use crate::response::Reader;
use crate::share::ShareId;
use crate::teams::{DirectoryTeamId, TeamName};
use crate::time::Timestamp;

fn person(text: &str, role: Role) -> Grantee {
    Grantee::Person {
        id: person_id(text),
        role,
    }
}

fn person_id(text: &str) -> PersonId {
    PersonId::try_from(text).unwrap()
}

#[test]
fn the_debug_output_of_a_grant_and_its_writes_holds_no_address() {
    let share = ShareId::from_random([2; 16]);
    let at = Timestamp::from_secs(1_700_000_000);
    let grant = Grant::new(
        share.clone(),
        person("bob@example.com", Role::Reader),
        person_id("alice@example.com"),
        at,
    );
    let write = GrantWrite::new(
        share.clone(),
        person("bob@example.com", Role::Admin),
        Some(Role::Reader),
        Granter::Admin(person_id("alice@example.com")),
        at,
    );
    let revoke = GrantRevoke::new(
        share,
        Reader::Person(person_id("bob@example.com")),
        Role::Reader,
        Revoker::Owner(person_id("alice@example.com")),
    );
    for debug in [
        format!("{grant:?}"),
        format!("{write:?}"),
        format!("{revoke:?}"),
        format!("{:?}", Granter::Owner(person_id("alice@example.com"))),
        format!("{:?}", Revoker::Admin(person_id("alice@example.com"))),
    ] {
        assert!(!debug.contains("example.com"), "{debug}");
        assert!(debug.contains("<principal>"), "{debug}");
    }
}

#[test]
fn a_granter_and_a_revoker_name_the_person_they_act_for() {
    let alice = person_id("alice@example.com");
    assert_eq!(Granter::Owner(alice.clone()).principal(), &alice);
    assert_eq!(Granter::Admin(alice.clone()).principal(), &alice);
    assert_eq!(Revoker::Owner(alice.clone()).admin(), None);
    assert_eq!(Revoker::Admin(alice.clone()).admin(), Some(&alice));
    assert_eq!(Revoker::Grantee.admin(), None);
    assert_eq!(Granter::Admin(alice.clone()).admin(), Some(&alice));
    assert_eq!(Granter::Owner(alice).admin(), None);
}

#[test]
fn the_debug_output_of_a_team_grant_its_write_and_its_revoke_holds_no_team_name_or_directory_id() {
    let share = ShareId::from_random([2; 16]);
    let at = Timestamp::from_secs(1_700_000_000);
    let team = Grantee::Team {
        name: TeamName::try_from("design").unwrap(),
        id: Some(DirectoryTeamId::try_from("02abc9x").unwrap()),
    };
    let grant = Grant::new(
        share.clone(),
        team.clone(),
        person_id("alice@example.com"),
        at,
    );
    let write = GrantWrite::new(
        share.clone(),
        team.clone(),
        None,
        Granter::Owner(person_id("alice@example.com")),
        at,
    );
    let revoke = GrantRevoke::new(share, team.reader(), Role::Reader, Revoker::Grantee)
        .with_team_id(team.team_id().cloned());
    for debug in [
        format!("{grant:?}"),
        format!("{write:?}"),
        format!("{team:?}"),
        format!("{revoke:?}"),
    ] {
        assert!(!debug.contains("design"), "{debug}");
        assert!(!debug.contains("02abc9x"), "{debug}");
        assert!(debug.contains("<principal>"), "{debug}");
    }
}
