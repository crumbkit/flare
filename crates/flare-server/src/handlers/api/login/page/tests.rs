//! The confirmation page's date.

use super::*;

#[test]
fn the_confirmation_page_names_the_expiry_as_a_long_date_in_a_time_element() {
    let page = Confirm {
        account: "alice@example.com",
        sign_out: None,
        code: "ABCD-EFGH",
        days: 90,
        expires: 1_795_303_800,
        token_input: "",
        back: "/cli/login",
    };
    let html = confirm(&crate::appearance::plain(), &page, None);
    assert!(
        html.contains("90 days, until <time datetime=\"2026-11-21T23:30:00Z\" data-form=\"long\">21 November 2026</time>."),
        "{html}"
    );
}
