use super::*;

#[test]
fn the_page_before_asking_shows_the_button_and_no_title_or_owner() {
    let page = document(
        "eve@example.com",
        "0123456789abcdef0123456789abcdef",
        Gate::Ask,
    );
    assert!(page.contains("<h1>You cannot open this flare</h1>"));
    assert!(page.contains("A flare is at this link, but it is not shared with you."));
    assert!(
        page.contains(
            "<form action=\"/s/0123456789abcdef0123456789abcdef/access\" method=\"post\">"
        )
    );
    assert!(page.contains("Ask the owner for access</button>"));
    assert!(!page.contains("<script"));
}

#[test]
fn the_page_after_asking_names_the_date_in_full_and_has_no_button() {
    // 1797120000 is 13 December 2026 at 00:00 UTC.
    let page = document(
        "eve@example.com",
        "0123456789abcdef0123456789abcdef",
        Gate::Asked(1_797_120_000),
    );
    assert!(page.contains("Your request for access was sent on <time datetime=\"2026-12-13T00:00:00Z\">13 December 2026</time>."), "{page}");
    assert!(!page.contains("<form"));
}

#[test]
fn the_page_after_a_failed_ask_says_to_try_again_and_keeps_the_button() {
    let page = document(
        "eve@example.com",
        "0123456789abcdef0123456789abcdef",
        Gate::Failed,
    );
    assert!(page.contains("Your request may not have been sent. Try again."));
    assert!(page.contains("Ask the owner for access</button>"));
    assert_eq!(
        reply("eve@example.com", "x", Gate::Failed).status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(
        reply("eve@example.com", "x", Gate::Ask).status(),
        StatusCode::FORBIDDEN
    );
}
