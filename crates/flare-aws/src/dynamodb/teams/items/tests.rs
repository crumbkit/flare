//! Unit tests of a team's item and the id it holds.

use super::{team_from, team_item};
use crate::dynamodb::items::{attr, number};
use flare_core::{Person, Team, TeamId, TeamName, TeamState, Timestamp};

fn name() -> TeamName {
    TeamName::try_from("design").unwrap()
}

fn team() -> Team {
    Team::new(
        name(),
        Person::try_from("ana@example.com").unwrap(),
        Timestamp::from_secs(20),
        TeamState::Active,
        1,
    )
}

#[test]
fn a_team_with_an_id_reads_back_from_its_item_with_that_id() {
    let written = team().with_id(Some(TeamId::from_random([7; 16])));
    let item = team_item(&written);
    assert!(item.contains_key(attr::TEAM_ID));
    assert_eq!(team_from(&item, &name()).unwrap(), written);
}

#[test]
fn a_team_item_without_an_id_reads_as_a_team_without_one() {
    let item = team_item(&team());
    assert!(!item.contains_key(attr::TEAM_ID));
    let read = team_from(&item, &name()).unwrap();
    assert_eq!(read.id(), None);
}

#[test]
fn a_team_item_with_a_malformed_id_is_malformed() {
    for bad in [
        aws_sdk_dynamodb::types::AttributeValue::S(String::new()),
        aws_sdk_dynamodb::types::AttributeValue::S("f 1".to_owned()),
        number(7),
    ] {
        let mut item = team_item(&team());
        item.insert(attr::TEAM_ID.to_owned(), bad.clone());
        assert!(team_from(&item, &name()).is_err(), "{bad:?}");
    }
}
