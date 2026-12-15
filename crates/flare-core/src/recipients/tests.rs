use super::{PastRecipient, most_recent_first};
use crate::{Email, Person, Timestamp};

fn person(text: &str) -> Person {
    Person::Email(Email::try_from(text).unwrap())
}

#[test]
fn the_list_order_is_most_recent_then_most_shared_then_by_identifier() {
    let mut list = vec![
        PastRecipient::new(person("old@example.org"), Timestamp::from_secs(10), 9),
        PastRecipient::new(person("zed@example.org"), Timestamp::from_secs(20), 1),
        PastRecipient::new(person("amy@example.org"), Timestamp::from_secs(20), 1),
        PastRecipient::new(person("big@example.org"), Timestamp::from_secs(20), 5),
    ];
    most_recent_first(&mut list);
    let order: Vec<&str> = list.iter().map(|one| one.person.as_str()).collect();
    assert_eq!(
        order,
        [
            "big@example.org",
            "amy@example.org",
            "zed@example.org",
            "old@example.org"
        ]
    );
}
