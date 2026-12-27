use super::{grouped, html, json, stamp, week_label};
use crate::appearance::{Look, Theme, plain};
use crate::usage::Counted;
use flare_contract::UsageReport;
use flare_core::{Budget, PrincipalId, Tally, Timestamp, Weeks};
use std::time::Duration;

/// Sunday 13 December 2026, 21:05 UTC.
const NOW: u64 = 1_797_195_900;

fn counted() -> Counted {
    let weeks = Weeks::before(Timestamp::from_secs(NOW), 12);
    let budget = Budget::new(
        flare_core::clock::instant() + Duration::from_secs(60),
        1_000,
    );
    let mut tally = Tally::new(&weeks, &budget);
    let owner = PrincipalId::try_from("sam@example.org").unwrap();
    tally.share(&owner, Timestamp::from_secs(NOW - 8 * 24 * 3_600));
    tally.versions(1_186);
    tally.team();
    Counted {
        usage: tally.finish(),
        at: Timestamp::from_secs(NOW),
    }
}

#[test]
fn the_time_line_reads_as_the_mockup_writes_it() {
    assert_eq!(stamp(NOW), "Counted at 21:05 UTC on 13 December 2026.");
}

#[test]
fn a_week_is_named_by_its_monday_with_a_short_month() {
    // Monday 14 September 2026.
    assert_eq!(week_label(1_789_344_000), "14 Sep");
}

#[test]
fn counts_group_their_digits_in_threes() {
    assert_eq!(grouped(0), "0");
    assert_eq!(grouped(412), "412");
    assert_eq!(grouped(1_186), "1,186");
    assert_eq!(grouped(1_234_567), "1,234,567");
}

#[test]
fn the_page_shows_seven_counts_the_chart_the_table_and_the_foot() {
    let page = html(&plain(), "robin@example.org", &counted(), true, None);
    assert!(page.contains("<title>Usage - flare</title>"));
    assert!(page.contains("<h1>Usage</h1>"));
    assert!(page.contains("Counted at 21:05 UTC on 13 December 2026."));
    assert_eq!(page.matches("class=\"stat\"").count(), 7);
    assert!(page.contains("<b>1,186</b><span>Versions published</span>"));
    assert!(page.contains("<b>1</b><span>Teams</span>"));
    assert!(page.contains("Each week, the last 12 complete weeks"));
    assert!(page.contains("Monday to Sunday, in UTC."));
    assert_eq!(page.matches("<tr><td>").count(), 12);
    assert!(page.contains("<tr><td>30 Nov</td><td>1</td><td>1</td></tr>"));
    assert!(page.contains("they stay in the server's log lines."));
    assert!(!page.contains("<script"));
}

#[test]
fn the_usage_page_keeps_its_times_in_utc_for_every_reader() {
    let page = html(&plain(), "robin@example.org", &counted(), true, None);
    assert!(!page.contains("data-form"), "{page}");
}

#[test]
fn a_page_without_teams_leaves_the_teams_tile_and_json_value_out() {
    let page = html(&plain(), "robin@example.org", &counted(), false, None);
    assert_eq!(page.matches("class=\"stat\"").count(), 6);
    assert!(!page.contains("<span>Teams</span>"));
    let report: UsageReport = serde_json::from_str(&json(&counted(), false)).unwrap();
    assert_eq!(report.teams, None);
}

#[test]
fn the_json_carries_the_same_numbers_as_the_page() {
    let report: UsageReport = serde_json::from_str(&json(&counted(), true)).unwrap();
    assert_eq!(report.counted_at, "2026-12-13T21:05:00Z");
    assert_eq!(
        (report.documents, report.versions_published, report.teams),
        (1, 1_186, Some(1))
    );
    assert_eq!(report.weeks.len(), 12);
    let last = report.weeks.last().unwrap();
    assert_eq!(last.week_of, "2026-11-30");
    assert_eq!((last.documents_shared, last.people_who_shared), (1, 1));
}

#[test]
fn neither_the_page_nor_the_json_names_an_owner() {
    let page = html(&plain(), "robin@example.org", &counted(), true, None);
    let report = json(&counted(), true);
    assert!(!page.contains("sam@example.org"));
    assert!(!report.contains("sam@example.org"));
    assert!(!report.contains("robin"));
}

#[test]
fn the_page_carries_the_header_with_flares_links_and_an_appearance_menu_that_returns_to_it() {
    let page = html(&plain(), "robin@example.org", &counted(), true, None);
    assert!(page.contains("<header class=\"bar\">"), "{page}");
    assert!(
        page.contains(
            "<nav aria-label=\"Flare\"><a href=\"/inbox\">Inbox</a><a href=\"/mine\">Shared by me</a></nav>"
        ),
        "{page}"
    );
    assert!(page.contains("<details class=\"appearance\">"), "{page}");
    assert!(
        page.contains("<input type=\"hidden\" name=\"back\" value=\"/flare/usage\">"),
        "{page}"
    );
    assert!(page.contains("<html lang=\"en\">"), "{page}");
}

#[test]
fn a_chosen_theme_marks_the_pages_root() {
    let dark = Look {
        theme: Theme::Dark,
        ..plain()
    };
    let page = html(&dark, "robin@example.org", &counted(), true, None);
    assert!(
        page.contains("<html lang=\"en\" data-theme=\"dark\">"),
        "{page}"
    );
    let pressed = "value=\"dark\" aria-pressed=\"true\"";
    assert!(page.contains(pressed), "{page}");
}

#[test]
fn the_page_loads_the_menus_script_and_no_other_when_the_build_embedded_it() {
    let page = html(
        &plain(),
        "robin@example.org",
        &counted(),
        true,
        Some("menus-ab12.js"),
    );
    assert_eq!(page.matches("<script").count(), 1, "{page}");
    assert!(
        page.contains("<script type=\"module\" src=\"/flare/assets/menus-ab12.js\"></script>"),
        "{page}"
    );
    let without = html(&plain(), "robin@example.org", &counted(), true, None);
    assert!(!without.contains("<script"), "{without}");
}
