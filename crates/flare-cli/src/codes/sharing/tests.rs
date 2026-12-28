use super::next_run::check_shares;
use super::{NextRun, Refused, SharingFailed};
use crate::cli::Cli;
use crate::codes::Failed;
use clap::CommandFactory as _;
use crumbkit::{Call, Failure as _, Recovery, RenderCall as _, Then};
use flare_contract::{ApiCode, Recovery as ApiRecovery};

const SERVER: &str = "https://flare.example.org";

/// The names of flare's commands, such as `grant` and `activity`.
fn commands() -> Vec<String> {
    Cli::command()
        .get_subcommands()
        .map(|command| command.get_name().to_owned())
        .collect()
}

/// Whether `text` names a flare command, as `flare grant` or `flare
/// activity`. `flare` counts only as a whole word: at the start of the text
/// or after a character that cannot be part of a name, such as a space, a
/// backtick, a bracket or a quote. So `reflare grant` and `re_flare grant`
/// name no command, and `(flare grant)` names one.
fn names_a_command(text: &str, commands: &[String]) -> bool {
    let in_a_name = |letter: char| letter.is_alphanumeric() || letter == '_' || letter == '-';
    text.match_indices("flare ").any(|(at, found)| {
        if text[..at].chars().next_back().is_some_and(in_a_name) {
            return false;
        }
        let word: String = text[at + found.len()..]
            .chars()
            .take_while(|letter| letter.is_ascii_alphanumeric() || *letter == '-')
            .collect();
        commands.contains(&word)
    })
}

#[test]
fn no_share_api_hint_that_names_a_flare_command_reaches_the_cli_as_a_hint() {
    let commands = commands();
    let mut checked = 0;
    for code in ApiCode::ALL.iter().copied() {
        let ApiRecovery::Hint { text } = code.recovery(SERVER) else {
            continue;
        };
        if !names_a_command(&text, &commands) {
            continue;
        }
        checked += 1;
        let recovery = Refused::new(code, None, SERVER).recovery();
        assert!(
            matches!(recovery, Recovery::Run(_) | Recovery::After { .. }),
            "{}: the hint `{text}` names a flare command, and the CLI prints {recovery:?}",
            code.text()
        );
    }
    assert!(
        checked >= 2,
        "the hints of partly_shared and bad_cursor name commands"
    );
}

#[test]
fn a_hint_that_names_flare_without_a_command_is_not_a_command() {
    let commands = commands();
    assert!(names_a_command(
        "run flare grant with the share id",
        &commands
    ));
    assert!(!names_a_command(
        "ask the operator of this flare deployment",
        &commands
    ));
    assert!(!names_a_command("check the flare id", &commands));
}

#[test]
fn a_hint_that_holds_flare_inside_another_word_names_no_command() {
    let commands = commands();
    assert!(!names_a_command("run reflare grant", &commands));
    assert!(names_a_command("run flare grant", &commands));
    assert!(names_a_command("run `flare grant`", &commands));
    assert!(names_a_command("flare grant with the share id", &commands));
}

#[test]
fn a_hint_that_holds_flare_after_punctuation_names_a_command() {
    let commands = commands();
    assert!(names_a_command("run it (flare grant)", &commands));
    assert!(names_a_command("run 'flare grant'", &commands));
    assert!(names_a_command("run \"flare grant\"", &commands));
    assert!(!names_a_command("run re_flare grant", &commands));
}

#[test]
fn the_repair_after_an_unreadable_write_names_a_flare_command() {
    let failed = SharingFailed::BadAnswer {
        server: SERVER.to_owned(),
        problem: "the answer was cut short".to_owned(),
        next: NextRun::CheckShares,
    };
    let Recovery::After { repair, .. } = failed.recovery() else {
        panic!("the recovery is {:?}", failed.recovery());
    };
    assert!(names_a_command(&repair, &commands()), "{repair}");
}

#[test]
fn a_not_found_refusal_with_no_server_and_no_share_has_no_fields() {
    let refused = Refused::new(ApiCode::ShareNotFound, None, "");
    assert!(refused.fields().is_empty(), "{:?}", refused.fields());
}

/// The names of `refused`'s fields, in order.
fn field_names(refused: &Refused) -> Vec<&str> {
    refused.fields().iter().map(|field| field.name()).collect()
}

#[test]
fn an_image_refusal_the_server_sends_keeps_its_fields_and_adds_no_image() {
    let refused = Refused::new(ApiCode::ImageBadPath, Some("bad".to_owned()), SERVER);
    assert_eq!(field_names(&refused), ["server"]);
}

#[test]
fn an_image_refusal_made_before_any_request_carries_the_image() {
    let refused = Refused::new(ApiCode::ImageBadPath, None, "").for_image("./a.png");
    assert_eq!(field_names(&refused), ["image"]);
    assert_eq!(
        refused.fields()[0].value(),
        &crumbkit::FieldValue::from("./a.png")
    );
    assert_eq!(refused.to_string(), ApiCode::ImageBadPath.title());
}

/// `flare share <FILE>`, the new share that a full share or comment thread
/// moves to.
fn new_share() -> Recovery {
    Recovery::Run(Call::new(&["share"]).arg("file"))
}

#[test]
fn a_share_api_refusal_that_asks_for_a_smaller_or_re_saved_file_repairs_then_retries() {
    let cases = [
        (
            ApiCode::ImageTooLarge,
            "make the image smaller, such as by saving a screenshot as JPEG",
        ),
        (ApiCode::TooManyPixels, "scale the image down"),
        (
            ApiCode::HtmlTooLarge,
            "make the file smaller, such as by inlining fewer or smaller assets",
        ),
        (ApiCode::HtmlNotUtf8, "save the file as UTF-8"),
        (
            ApiCode::UploadTooLarge,
            "make the file or its images smaller",
        ),
        (
            ApiCode::SlowBody,
            "use a faster connection, or make the file or its images smaller",
        ),
    ];
    for (code, repair) in cases {
        assert_eq!(
            Refused::new(code, None, SERVER).recovery(),
            Recovery::after(repair, Then::Retry),
            "{}",
            code.text()
        );
    }
}

#[test]
fn a_full_share_a_changed_kind_and_a_full_comment_thread_run_flare_share_for_a_new_share() {
    for code in [
        ApiCode::TooManyVersions,
        ApiCode::VersionKindChanged,
        ApiCode::TooManyComments,
    ] {
        assert_eq!(
            Refused::new(code, None, SERVER).recovery(),
            new_share(),
            "{}",
            code.text()
        );
    }
}

#[test]
fn a_person_at_their_comment_limit_edits_a_comment_or_asks_the_owner_for_a_new_flare() {
    let refused = Refused::new(ApiCode::TooManyYourComments, None, SERVER);
    let edit = Call::new(&["comment-edit"]).arg("comment").arg("body");
    assert_eq!(refused.recovery(), Recovery::Run(edit.clone()));
    let line = edit
        .render(&mut Cli::command())
        .expect("flare comment-edit renders");
    assert_eq!(line, "flare comment-edit <COMMENT> --body <TEXT>");
    assert_eq!(
        refused.alternatives(),
        vec![Recovery::hint(
            "ask the flare's owner to share the file again as a new flare"
        )]
    );
}

#[test]
fn no_share_api_hint_that_says_to_share_again_reaches_the_cli_as_a_hint() {
    let mut checked = 0;
    for code in ApiCode::ALL.iter().copied() {
        let ApiRecovery::Hint { text } = code.recovery(SERVER) else {
            continue;
        };
        if !(text.contains("share again") || text.contains("as a new")) {
            continue;
        }
        checked += 1;
        let recovery = Refused::new(code, None, SERVER).recovery();
        assert!(
            matches!(recovery, Recovery::Run(_) | Recovery::After { .. }),
            "{}: the hint `{text}` says to share again, and the CLI prints {recovery:?}",
            code.text()
        );
    }
    assert_eq!(checked, 8, "eight share API hints say to share again");
}

#[test]
fn a_refusal_of_a_token_commands_token_signs_in_its_way_then_retries() {
    for code in [ApiCode::SignInNeeded, ApiCode::BadCredential] {
        let refused =
            Refused::new(code, None, SERVER).with_helper(Some("/usr/local/bin/sso-token"));
        assert_eq!(
            refused.recovery(),
            Recovery::after(
                "sign in the way the token command /usr/local/bin/sso-token expects; client.token_command in flare's config file names it",
                Then::Retry,
            ),
            "{}",
            code.text()
        );
    }
}

#[test]
fn a_refusal_of_a_saved_token_hands_flare_login_to_a_person() {
    for code in [ApiCode::SignInNeeded, ApiCode::BadCredential] {
        let refused = Refused::new(code, None, SERVER);
        assert!(
            matches!(refused.recovery(), Recovery::Terminal(_)),
            "{}: {:?}",
            code.text(),
            refused.recovery()
        );
    }
}

/// `code` as the answer to a read, to a write of a share and to a comment
/// that sent a key: the recovery of each.
fn read_write_and_keyed(code: ApiCode) -> [Recovery; 3] {
    let refused = || Failed::from(Refused::new(code, None, SERVER));
    [
        refused().recovery(),
        refused().after_a_write().recovery(),
        refused().after_a_keyed_write(again()).recovery(),
    ]
}

/// The comment command with the key it drew.
fn again() -> Call {
    Call::new(&["comment"]).arg("flare").value("key", "k1")
}

#[test]
fn a_passed_deadline_or_a_fault_repeats_a_read_and_never_repeats_a_write_that_may_have_happened() {
    for code in [ApiCode::ServerDeadline, ApiCode::ServerFault] {
        let [read, write, keyed] = read_write_and_keyed(code);
        assert_eq!(read, Recovery::Retry, "{}", code.text());
        assert_eq!(write, check_shares(), "{}", code.text());
        assert_eq!(keyed, Recovery::Run(again()), "{}", code.text());
    }
}

#[test]
fn a_refusal_that_the_server_gives_before_a_write_starts_recovers_as_a_read_does() {
    for code in [
        ApiCode::ServerBusy,
        ApiCode::SlowBody,
        ApiCode::UnreadableBody,
        ApiCode::UploadTooLarge,
        ApiCode::NotFound,
        ApiCode::MethodNotAllowed,
        ApiCode::BadCredential,
    ] {
        let [read, write, keyed] = read_write_and_keyed(code);
        assert_eq!(write, read, "{}", code.text());
        assert_eq!(keyed, read, "{}", code.text());
    }
}

#[test]
fn an_image_over_the_upload_limit_asks_for_a_smaller_image_then_retries() {
    let failed = SharingFailed::ImageOverUpload {
        image: "shot.png".to_owned(),
        bytes: 5_000_000,
        limit: "4 MiB".to_owned(),
    };
    assert_eq!(
        failed.recovery(),
        Recovery::after(
            "make the image smaller, such as by saving a screenshot as JPEG",
            Then::Retry,
        )
    );
}

#[test]
fn a_reader_who_cannot_leave_a_flare_through_a_team_is_warned_then_given_flare_teams_remove() {
    let refused = Refused::new(ApiCode::GrantThroughTeam, None, SERVER);
    let remove = Call::new(&["teams", "remove"]).arg("name").arg("with");
    assert_eq!(
        refused.recovery(),
        Recovery::after(
            "note that leaving the team also ends your access to everything else shared with it",
            Then::Run(remove.clone()),
        )
    );
    // The command keeps the question that `flare teams remove` asks
    // before it removes anyone, so it carries no `--yes`.
    let line = remove
        .render(&mut Cli::command())
        .expect("flare teams remove renders");
    assert_eq!(line, "flare teams remove <NAME> --with <PERSON>");
    assert_eq!(
        refused.alternatives(),
        vec![Recovery::hint(
            "if an everyone grant gives you the flare, ask the flare's owner to revoke it"
        )]
    );
}
