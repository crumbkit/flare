use super::{Failed, TeamsFailed};
use crumbkit::{Call, Failure as _, Field, Recovery};

/// The message and the fields of `failed`.
fn shown(failed: &Failed) -> (String, Vec<Field<'_>>) {
    (failed.to_string(), failed.fields())
}

#[test]
fn state_unusable_prints_its_message_as_given_and_gives_the_path_as_a_field() {
    let named = Failed::StateUnusable {
        path: Some("/state/flare/board/key".to_owned()),
        problem: "/state/flare/board/key: Not a directory (os error 20)".to_owned(),
    };
    assert_eq!(
        shown(&named),
        (
            "/state/flare/board/key: Not a directory (os error 20)".to_owned(),
            vec![Field::new("path", "/state/flare/board/key")]
        )
    );
    let unnamed = Failed::StateUnusable {
        path: None,
        problem:
            "neither XDG_STATE_HOME nor HOME is an absolute path, so flare has no state directory"
                .to_owned(),
    };
    assert_eq!(
        shown(&unnamed),
        (
            "neither XDG_STATE_HOME nor HOME is an absolute path, so flare has no state directory"
                .to_owned(),
            vec![Field::new("path", None::<&str>)]
        )
    );
}

#[test]
fn opener_failed_prints_the_program_it_names_and_gives_it_as_a_field() {
    let named = Failed::OpenerFailed {
        program: Some("/usr/bin/open".to_owned()),
        problem: "ran past its deadline of 10 seconds".to_owned(),
    };
    assert_eq!(
        shown(&named),
        (
            "the program that opens the browser failed: /usr/bin/open ran past its deadline of 10 seconds"
                .to_owned(),
            vec![Field::new("program", "/usr/bin/open")]
        )
    );
    let unnamed = Failed::OpenerFailed {
        program: None,
        problem: "the server's answer names no opener file".to_owned(),
    };
    assert_eq!(
        shown(&unnamed),
        (
            "the program that opens the browser failed: the server's answer names no opener file"
                .to_owned(),
            vec![Field::new("program", None::<&str>)]
        )
    );
}

#[test]
fn teams_changed_names_both_sources_and_revokes_the_team_grant_it_found() {
    let changed = Failed::Teams(TeamsFailed::Changed {
        recorded: "stored".to_owned(),
        configured: "directory".to_owned(),
        share: "0123456789abcdef0123456789abcdef".to_owned(),
        team: "design".to_owned(),
    });
    let (message, fields) = shown(&changed);
    assert!(
        message.contains("stored teams") && message.contains("hosted.teams names directory teams"),
        "{message}"
    );
    assert!(
        message.contains("team:design") && message.contains("0123456789abcdef0123456789abcdef"),
        "{message}"
    );
    assert_eq!(fields[0], Field::new("recorded", "stored"));
    assert_eq!(changed.code().as_str(), "flare::config::teams_changed");
    let Recovery::Run(call) = changed.recovery() else {
        panic!("{:?}", changed.recovery());
    };
    assert_eq!(
        call,
        Call::new(&["revoke"])
            .value("id", "0123456789abcdef0123456789abcdef")
            .value("with", "team:design")
            .flag("yes")
    );
}

#[test]
fn identity_changed_names_both_kinds_and_gives_the_recorded_one_as_a_field() {
    let changed = Failed::IdentityChanged {
        recorded: "email".to_owned(),
        configured: "username".to_owned(),
    };
    assert_eq!(
        shown(&changed),
        (
            "the share API's table names people by email, and hosted.identity names them by username"
                .to_owned(),
            vec![Field::new("recorded", "email")]
        )
    );
    assert_eq!(changed.code().as_str(), "flare::config::identity_changed");
}

#[test]
fn the_labels_hint_names_each_step_in_order() {
    let repair = super::StateRepair::DeleteLabels {
        server: "https://flare.example".to_owned(),
    };
    assert_eq!(
        repair.recovery("/state/flare/labels.json"),
        Recovery::hint(
            "write down the label of every server that /state/flare/labels.json lists; then delete the file; then run `flare login <server> --label <its noted label>` once for each of those servers, and last for https://flare.example; a server you skip keeps its earlier token, which stays valid until it expires"
        )
    );
}

#[test]
fn a_sign_out_on_a_table_of_the_other_kind_says_nothing_was_ended_and_names_no_person() {
    let changed = Failed::SignOutIdentityChanged {
        recorded: "username".to_owned(),
        configured: "email".to_owned(),
    };
    assert_eq!(
        shown(&changed),
        (
            "the share API's table names people by username, and hosted.identity names them by email, so flare people sign-out ended no session and revoked no token"
                .to_owned(),
            vec![Field::new("recorded", "username")]
        )
    );
    assert_eq!(changed.code().as_str(), "flare::config::identity_changed");
    assert_eq!(
        changed.recovery(),
        Recovery::hint(
            "run flare people sign-out with the config that flare serve runs with, whose hosted.identity names people as the table does"
        )
    );
}
