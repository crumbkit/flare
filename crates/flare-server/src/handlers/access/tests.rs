use super::*;
use crate::appearance::{Theme, plain};
use crate::brand::{Brand, BrandName, Branding};

const ID: &str = "0123456789abcdef0123456789abcdef";

#[test]
fn the_page_before_asking_shows_the_button_and_no_title_or_owner() {
    let page = document(
        &plain(),
        "eve@example.com",
        "0123456789abcdef0123456789abcdef",
        Gate::Ask,
        None,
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
    // 1795303800 is 21 November 2026 at 23:30 UTC.
    let page = document(
        &plain(),
        "eve@example.com",
        "0123456789abcdef0123456789abcdef",
        Gate::Asked(1_795_303_800),
        None,
    );
    assert!(page.contains("Your request for access was sent on <time datetime=\"2026-11-21T23:30:00Z\" data-form=\"long\">21 November 2026</time>."), "{page}");
    assert!(!page.contains("/access\""), "{page}");
    assert!(!page.contains("Ask the owner for access"), "{page}");
}

#[test]
fn the_page_after_a_failed_ask_says_to_try_again_and_keeps_the_button() {
    let page = document(
        &plain(),
        "eve@example.com",
        "0123456789abcdef0123456789abcdef",
        Gate::Failed,
        None,
    );
    assert!(page.contains("Your request may not have been sent. Try again."));
    assert!(page.contains("Ask the owner for access</button>"));
    assert_eq!(
        reply(&plain(), "eve@example.com", "x", Gate::Failed).status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(
        reply(&plain(), "eve@example.com", "x", Gate::Ask).status(),
        StatusCode::FORBIDDEN
    );
}

#[test]
fn the_page_carries_the_deployments_brand_and_the_readers_theme_and_its_menu_returns_to_the_link() {
    let brand = Branding::new(Brand::default().with_name(BrandName::try_from("Acme").unwrap()));
    let look = Look {
        brand: &brand,
        theme: Theme::Dark,
    };
    let page = document(&look, "eve@example.com", ID, Gate::Ask, None);
    assert!(
        page.contains("<html lang=\"en\" data-theme=\"dark\">"),
        "{page}"
    );
    assert!(
        page.contains("<title>You cannot open this flare - Acme</title>"),
        "{page}"
    );
    assert!(page.contains("<span class=\"brand\">Acme</span>"), "{page}");
    assert!(
        page.contains(&format!(
            "<input type=\"hidden\" name=\"back\" value=\"/s/{ID}\">"
        )),
        "{page}"
    );
    assert!(!page.contains("<script"), "{page}");
}

#[test]
fn the_page_loads_only_the_menus_script_when_the_build_embedded_it() {
    for gate in [
        Gate::Ask,
        Gate::Asked(1_797_120_000),
        Gate::Failed,
        Gate::Limit,
    ] {
        let page = document(
            &plain(),
            "eve@example.com",
            ID,
            gate,
            Some("menus-AbCd1234.js"),
        );
        assert!(
            page.contains(
                "<script type=\"module\" src=\"/flare/assets/menus-AbCd1234.js\"></script>\n</head>"
            ),
            "{gate:?}: {page}"
        );
        assert_eq!(page.matches("<script").count(), 1, "{gate:?}: {page}");
    }
}

#[test]
fn the_page_at_the_days_limit_says_to_ask_tomorrow_and_has_no_button() {
    let page = document(&plain(), "eve@example.com", ID, Gate::Limit, None);
    assert!(
        page.contains("You have asked for access to 20 flares today, the most in one day. You can ask again tomorrow."),
        "{page}"
    );
    assert!(!page.contains("/access\""), "{page}");
    assert!(!page.contains("Ask the owner for access"), "{page}");
    assert_eq!(
        reply(&plain(), "eve@example.com", ID, Gate::Limit).status(),
        StatusCode::TOO_MANY_REQUESTS
    );
}
