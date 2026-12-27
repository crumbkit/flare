//! Unit tests of the comment item.

use super::{comment_attributes, comment_from};
use crate::dynamodb::items::{Item, Rev};
use flare_core::{Comment, CommentBody, CommentId, Email, Person, Position, ShareId, Timestamp};

#[test]
fn a_comment_by_any_address_sign_in_admits_reads_back_in_the_comment_list() {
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
        let comment = Comment::new(
            CommentId::from_random([4; 16]),
            ShareId::from_random([3; 16]),
            None,
            Person::Email(email).principal_id(),
            Some(CommentBody::try_from("A comment").unwrap()),
            Timestamp::from_secs(1_700_000_000),
            Position::new(7),
        );
        let rev = Rev::from_bytes([5; 16]);
        let item: Item = comment_attributes(&comment, &rev)
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .collect();
        assert_eq!(comment_from(&item), Ok((comment, rev)), "{text}");
    }
    assert!(admitted > 0);
}
