use super::{Counted, kind_of};
use crate::dynamodb::keys::Key;
use flare_core::{
    CommentId, Group, KeyId, PersonId, Position, PrincipalId, ShareId, ShareVersion, TeamName,
    Timestamp,
};

fn sorted(key: &Key) -> Counted {
    kind_of(&key.pk, &key.sk)
}

fn share() -> ShareId {
    ShareId::from_random([5; 16])
}

#[test]
fn a_shares_item_and_its_versions_count_as_a_share_and_versions() {
    assert_eq!(sorted(&Key::share(&share())), Counted::Share);
    let second = ShareVersion::try_from(2).unwrap();
    assert_eq!(sorted(&Key::version(&share(), second)), Counted::Version);
}

#[test]
fn only_the_everyone_grant_counts_and_a_persons_grant_is_other() {
    let everyone = Group::Everyone.principal_id();
    assert_eq!(sorted(&Key::grant(&share(), &everyone)), Counted::Everyone);
    let person = PrincipalId::try_from("ana@example.org").unwrap();
    assert_eq!(sorted(&Key::grant(&share(), &person)), Counted::Other);
}

#[test]
fn a_comment_counts_and_its_pointer_event_and_count_do_not() {
    let position = Position::new(7);
    assert_eq!(sorted(&Key::comment(&share(), position)), Counted::Comment);
    assert_eq!(
        sorted(&Key::comment_event(&share(), position)),
        Counted::Other
    );
    assert_eq!(sorted(&Key::comment_count(&share())), Counted::Other);
    let author = PersonId::try_from("ana@example.org").unwrap();
    assert_eq!(
        sorted(&Key::comment_author_count(&share(), &author)),
        Counted::Other
    );
    let pointer = Key::comment_pointer(&CommentId::from_random([2; 16]));
    assert_eq!(sorted(&pointer), Counted::Other);
}

#[test]
fn a_responses_link_names_the_response_and_the_flares_side_is_other() {
    let response = ShareId::from_random([9; 16]);
    assert_eq!(
        sorted(&Key::pair(&response, &share())),
        Counted::Response(response)
    );
    assert_eq!(
        sorted(&Key::link(&share(), Position::new(3))),
        Counted::Other
    );
}

#[test]
fn a_teams_item_counts_and_a_sealing_key_or_entry_is_other() {
    let team = TeamName::try_from("design").unwrap();
    assert_eq!(sorted(&Key::team(&team)), Counted::Team);
    let sealing = Key::sealing_key(KeyId::FIRST);
    assert_eq!(sorted(&sealing), Counted::Other);
    let owner = PersonId::try_from("ana@example.org").unwrap();
    let entry = Key::owner_entry(&owner, Timestamp::from_secs(1), &share());
    assert_eq!(sorted(&entry), Counted::Other);
}
