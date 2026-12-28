use super::names_share;
use crate::dynamodb::keys::Key;
use flare_core::ShareId;

fn share() -> ShareId {
    ShareId::from_random([0xab; 16])
}

fn key(pk: &str, sk: &str) -> Key {
    let id = share();
    let other = ShareId::from_random([0xcd; 16]);
    Key {
        pk: pk
            .replace("{id}", id.as_str())
            .replace("{other}", other.as_str()),
        sk: sk
            .replace("{id}", id.as_str())
            .replace("{other}", other.as_str()),
    }
}

#[test]
fn keys_that_hold_the_id_where_a_share_id_goes_name_the_share() {
    let named = [
        ("SHARE#{id}", "G#ana@example.com"),
        ("CMTF#{id}", "K#ana@example.com#plans"),
        ("RESP#{id}", "F#{other}"),
        ("RE#{id}", "P#00000000000000000001"),
        ("ASK#{id}", "R#jo@example.com"),
        ("OWN#ana@example.com", "E#00000000000000000001#{id}"),
        ("TO#jo@example.com", "E#00000000000000000001#{id}"),
        ("TEAM#design", "E#00000000000000000001#{id}"),
        ("EVERYONE", "E#00000000000000000001#{id}"),
        ("ACT#jo@example.com", "A#{id}#00000000000000000007"),
        ("ACT#everyone", "R#{id}#{other}"),
        ("ACT#jo@example.com", "R#{other}#{id}"),
        ("SEEN#jo@example.com", "F#{id}"),
        ("RESP#{other}", "F#{id}"),
        (
            "ASKOF#ana@example.com",
            "A#00000000000000000001#{id}#jo@example.com",
        ),
    ];
    for (pk, sk) in named {
        assert!(names_share(&key(pk, sk), &share()), "{pk} {sk}");
    }
}

#[test]
fn keys_that_hold_the_id_inside_text_a_person_chose_do_not_name_the_share() {
    let kept = [
        ("OWN#x{id}@example.com", "N#shares"),
        ("OWN#x{id}@example.com", "E#00000000000000000001#{other}"),
        ("TO#x{id}@example.com", "E#00000000000000000001#{other}"),
        ("SHARE#{other}", "G#x{id}@example.com"),
        ("CMTF#{other}", "K#ana@example.com#{id}"),
        ("TEAM#{id}", "E#00000000000000000001#{other}"),
        ("CUR#ana@example.com", "N#{id}"),
        ("LABELS#ana@example.com", "L#{id}"),
        ("ACT#{id}@example.com", "A#{other}#00000000000000000007"),
        ("SEEN#{id}@example.com", "F#{other}"),
        (
            "ASKOF#ana@example.com",
            "A#00000000000000000001#{other}#{id}@example.com",
        ),
        ("ASK#{other}", "R#{id}@example.com"),
        ("ASKOF#ana@example.com", "A##{id}#jo@example.com"),
        ("ASKOF#ana@example.com", "A#1#{id}#jo@example.com"),
        (
            "ASKOF#ana@example.com",
            "A#000000000000000000001#{id}#jo@example.com",
        ),
        ("SESS#{id}", "SESS"),
    ];
    for (pk, sk) in kept {
        assert!(!names_share(&key(pk, sk), &share()), "{pk} {sk}");
    }
}
