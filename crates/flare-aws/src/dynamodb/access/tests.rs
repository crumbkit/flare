//! Unit tests of the items of an access request.

use super::{item, owner_key, request_of};
use flare_core::{AccessRequest, Email, Person, PersonId, ShareId, Timestamp};

#[test]
fn a_request_from_any_address_sign_in_admits_reads_back_in_the_owners_list() {
    let owner = PersonId::try_from("owner@example.com").unwrap();
    let mut admitted = 0;
    for text in [
        "ana@example.com",
        "team:ana@example.com",
        "Team:Ana@Example.com",
        "everyone@example.com",
    ] {
        let Ok(email) = Email::try_from(text) else {
            continue;
        };
        admitted += 1;
        let requester = Person::Email(email).principal_id();
        let request = AccessRequest::new(
            ShareId::from_random([3; 16]),
            owner.clone(),
            requester,
            Timestamp::from_secs(1_700_000_000),
        );
        let read = request_of(&item(&owner_key(&request), &request));
        assert_eq!(read, Ok(request), "{text}");
    }
    assert!(admitted > 0);
}
