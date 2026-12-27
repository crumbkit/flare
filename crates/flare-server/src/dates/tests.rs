//! The dates every server page writes.

use super::*;

/// 21 November 2026 at 23:30 UTC, which is 22 November in Berlin.
const LATE: u64 = 1_795_303_800;

#[test]
fn one_moment_gives_each_form_the_pages_show() {
    assert_eq!(date(LATE, Form::Short), "21 Nov 2026");
    assert_eq!(date(LATE, Form::Long), "21 November 2026");
    assert_eq!(utc(LATE), "2026-11-21T23:30:00Z");
    assert_eq!(day_month(LATE), "21 Nov");
    assert_eq!(clock(LATE), "23:30");
}

#[test]
fn the_first_day_of_1970_has_no_leading_zero() {
    assert_eq!(date(0, Form::Short), "1 Jan 1970");
    assert_eq!(date(0, Form::Long), "1 January 1970");
    assert_eq!(clock(0), "00:00");
}

#[test]
fn a_shown_date_names_its_utc_time_and_its_form() {
    assert_eq!(
        element(LATE, Form::Short),
        "<time datetime=\"2026-11-21T23:30:00Z\" data-form=\"short\">21 Nov 2026</time>"
    );
    assert_eq!(
        element(LATE, Form::Long),
        "<time datetime=\"2026-11-21T23:30:00Z\" data-form=\"long\">21 November 2026</time>"
    );
}
