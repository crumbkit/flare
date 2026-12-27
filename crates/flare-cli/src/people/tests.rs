use super::{SIGNED_IN_AGAIN, question, stopped};
use crate::codes::Failed;
use crumbkit::{Failure as _, Field, Recovery};
use flare_core::{Email, Person, SignOutError, SignedOut};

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

/// The message, the fields and the recovery of a failure.
fn shown(failed: &Failed) -> (String, Vec<Field<'_>>, Recovery) {
    (failed.to_string(), failed.fields(), failed.recovery())
}

#[test]
fn a_stop_while_the_tokens_are_revoked_names_what_it_ended_and_asks_for_a_rerun() {
    let failed = stopped(SignOutError::Tokens {
        done: SignedOut::new(3, true, 1),
    });
    assert_eq!(
        shown(&failed),
        (
            "the share API's stores did not answer: the table did not answer while the codes were deleted and the tokens revoked; it ended 3 sessions and revoked 1 token before it stopped".to_owned(),
            vec![
                Field::new("sessions_ended", 3_usize),
                Field::new("signed_in_during", true),
                Field::new("tokens_revoked", 1_usize),
            ],
            Recovery::Retry
        )
    );
    assert_eq!(failed.code().as_str(), "flare::stores::unavailable");
}

#[test]
fn a_stop_while_the_sessions_end_counts_one_session_and_no_token() {
    let failed = stopped(SignOutError::Sessions {
        done: SignedOut::new(1, false, 0),
    });
    assert_eq!(
        failed.to_string(),
        "the share API's stores did not answer: the table did not answer while the sessions ended, so no token was revoked; it ended 1 session and revoked no token before it stopped"
    );
    assert_eq!(failed.fields()[1], Field::new("signed_in_during", false));
}

#[test]
fn the_sign_in_warning_and_the_stops_name_no_person() {
    let texts = [
        SIGNED_IN_AGAIN.to_owned(),
        stopped(SignOutError::Tokens {
            done: SignedOut::new(2, true, 1),
        })
        .to_string(),
        stopped(SignOutError::Sessions {
            done: SignedOut::new(0, false, 0),
        })
        .to_string(),
    ];
    for text in texts {
        assert!(!text.contains('@'), "{text}");
        assert!(!text.contains("ana"), "{text}");
    }
}
