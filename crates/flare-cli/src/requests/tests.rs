//! Unit tests of how `flare requests` writes a request's day and its
//! count line.

use super::{RequestsSummary, day};

#[test]
fn a_day_is_written_with_its_number_short_month_and_year() {
    assert_eq!(day("2026-12-13T10:00:00Z"), "13 Dec 2026");
    assert_eq!(day("2026-01-09T00:00:00Z"), "9 Jan 2026");
}

#[test]
fn a_time_that_is_not_rfc_3339_is_shown_as_it_came() {
    for text in [
        "",
        "yesterday",
        "2026-13-01T00:00:00Z",
        "26-12-13T00:00:00Z",
    ] {
        assert_eq!(day(text), text);
    }
}

#[test]
fn the_count_line_names_one_many_or_the_newest_hundred_with_a_blank_line_and_is_empty_for_none() {
    let line = |count, more| RequestsSummary { count, more }.to_string();
    assert_eq!(line(0, false), "");
    assert_eq!(line(1, false), "1 live request on flares you own.\n\n");
    assert_eq!(
        line(2, false),
        "2 live requests on flares you own, newest first.\n\n"
    );
    assert_eq!(
        line(100, true),
        "The 100 newest live requests on flares you own. Older ones are not shown.\n\n"
    );
}

#[test]
fn each_row_prints_its_grant_command_as_its_one_child_line() {
    use crumbkit::Row as _;
    let row = super::RequestRow {
        requester: "sam@example.org".to_owned(),
        day: "13 Dec 2026".to_owned(),
        title: "Plan".to_owned(),
        share: "3f9c0a17e2b44d6f8a1c5b7e9d20f4a6".to_owned(),
        asked: "2026-12-13T10:00:00Z".to_owned(),
        grant: "flare grant 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6 --with sam@example.org".to_owned(),
    };
    let children = super::RequestRow::CHILDREN.expect("child lines");
    assert_eq!(children.lines_for(&row), vec![row.grant.clone()]);
}

#[test]
fn the_grant_line_renders_against_flares_own_grant_command_and_quotes_each_value() {
    use clap::CommandFactory as _;
    let mut flare = crate::cli::Cli::command();
    let share = "3f9c0a17e2b44d6f8a1c5b7e9d20f4a6";
    assert_eq!(
        super::grant_call(share, "sam@example.org", &mut flare),
        format!("flare grant {share} --with sam@example.org")
    );
    assert_eq!(
        super::grant_call(share, "o'brien$(x)@x.example", &mut flare),
        format!("flare grant {share} --with 'o'\\''brien$(x)@x.example'")
    );
    // The render goes through flare's commands, not the fallback: a call
    // that names a command flare lacks is refused.
    let missing = crumbkit::Call::new(&["grants-of"]).value("id", share);
    assert!(crumbkit::RenderCall::render(&missing, &mut flare).is_err());
}
