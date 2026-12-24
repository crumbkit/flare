use super::question;
use flare_core::{Email, Person};

#[test]
fn the_confirmation_names_the_person_and_the_sites_origin() {
    let ada = Person::from(Email::try_from("ada@content.example").unwrap());
    assert_eq!(
        question(&ada, "https://flare.content.example"),
        "End every session and revoke every token of ada@content.example on https://flare.content.example?"
    );
    let username = Person::try_from("ada").unwrap();
    assert_eq!(
        question(&username, "https://flare.content.example"),
        "End every session and revoke every token of ada on https://flare.content.example?"
    );
}
