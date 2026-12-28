use super::{Found, mark_failed, question};
use flare_core::ShareId;

fn id() -> ShareId {
    ShareId::try_from("7f3c09b1d4e2a8c6f5b7e0d1c2a3e1a9").unwrap()
}

#[test]
fn the_owner_is_asked_with_the_title_and_the_version_count() {
    let found = Found::Share {
        title: "Budget review".to_owned(),
        versions: 4,
        owner: None,
    };
    assert_eq!(
        question(&id(), &found),
        "Delete the share 7f3c…e1a9, \"Budget review\"? Its text, all 4 versions, its images and comments, and every grant are erased for everyone. This cannot be undone. Backups of this site may keep the text for a time."
    );
}

#[test]
fn the_operator_is_asked_with_the_owner_too() {
    let found = Found::Share {
        title: "Budget review".to_owned(),
        versions: 4,
        owner: Some("ana@example.com".to_owned()),
    };
    assert_eq!(
        question(&id(), &found),
        "Delete the share 7f3c…e1a9, \"Budget review\", owned by ana@example.com? Its text, all 4 versions, its images and comments, and every grant are erased for everyone. This cannot be undone. Backups of this site may keep the text for a time."
    );
}

#[test]
fn a_share_of_one_version_reads_its_1_version() {
    let found = Found::Share {
        title: "Notes".to_owned(),
        versions: 1,
        owner: None,
    };
    assert!(
        question(&id(), &found).contains("Its text, its 1 version, its images"),
        "{}",
        question(&id(), &found)
    );
}

#[test]
fn a_stopped_delete_is_asked_to_finish() {
    assert_eq!(
        question(&id(), &Found::Stopped),
        "Finish deleting the share 7f3c…e1a9? An earlier delete of it stopped part way."
    );
}

#[test]
fn a_mark_the_table_did_not_answer_says_the_share_may_still_be_readable() {
    let text = mark_failed().to_string();
    assert!(text.contains("the share may still be readable"), "{text}");
    assert!(
        text.contains("running the same command again starts or finishes the delete"),
        "{text}"
    );
    assert!(!text.contains("nobody can read"), "{text}");
}
