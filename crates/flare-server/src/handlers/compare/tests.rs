//! The compare page's query and markup, against artboards 10, 12 and 13 of
//! the signed Flare page mockups.

use super::*;
use crate::appearance::{Theme, plain};
use crate::brand::{Brand, BrandName, Branding};

#[test]
fn a_query_of_one_from_and_one_to_names_the_pair_older_first() {
    assert_eq!(pair(Some("from=2&to=4")), Some((2, 4)));
    assert_eq!(pair(Some("to=2&from=4")), Some((2, 4)));
    assert_eq!(pair(Some("from=3&to=3")), Some((3, 3)));
}

#[test]
fn a_query_with_a_missing_repeated_unknown_or_non_positive_value_names_no_pair() {
    for query in [
        None,
        Some(""),
        Some("from=2"),
        Some("to=2"),
        Some("from=0&to=2"),
        Some("from=-1&to=2"),
        Some("from=two&to=4"),
        Some("from=1&to=4&from=2"),
        Some("from=1&to=4&version=2"),
    ] {
        assert_eq!(pair(query), None, "{query:?}");
    }
    assert_eq!(pair(Some("from=1&to=4")), Some((1, 4)));
}

#[test]
fn a_count_names_one_word_or_groups_the_thousands_of_many() {
    assert_eq!(words(1, "added"), "1 word added");
    assert_eq!(words(0, "removed"), "0 words removed");
    assert_eq!(words(9, "added"), "9 words added");
    assert_eq!(words(2140, "added"), "2,140 words added");
    assert_eq!(words(1_234_567, "removed"), "1,234,567 words removed");
}

fn versions(texts: Option<(&str, &str)>, older: u32, newer: u32) -> Versions {
    Versions {
        id: String::from("0123456789abcdef0123456789abcdef"),
        title: String::from("Release <notes>"),
        latest: 4,
        older,
        newer,
        texts: texts.map(|(old, new)| (old.to_owned(), new.to_owned())),
    }
}

#[test]
fn the_page_heads_the_comparison_with_the_linked_title_and_the_form_selects_the_pair() {
    let shown = versions(Some(("a\n", "b\n")), 2, 4);
    let comparison = flare_render::compare("a\n", "b\n", BUDGET);
    let html = document(&plain(), "bo@example.com", &shown, Some(&comparison), None);
    assert!(
        html.contains("<div class=\"page-head\"><a href=\"/s/0123456789abcdef0123456789abcdef\">Release &lt;notes&gt;</a><h1>Changes from version 2 to version 4</h1></div>"),
        "{html}"
    );
    assert!(
        html.contains("<select id=\"from\" name=\"from\"><option value=\"4\">4</option><option value=\"3\">3</option><option value=\"2\" selected>2</option><option value=\"1\">1</option></select>"),
        "{html}"
    );
    assert!(
        html.contains("<select id=\"to\" name=\"to\"><option value=\"4\" selected>4</option>"),
        "{html}"
    );
    assert!(
        html.contains("<p class=\"counts\"><span class=\"add\">1 word added</span><span class=\"rem\">1 word removed</span></p>"),
        "{html}"
    );
    assert!(!html.contains("class=\"notice\""), "{html}");
    assert!(!html.contains("<script"), "{html}");
}

#[test]
fn a_comparison_by_line_says_so_above_the_counts_and_one_by_word_does_not() {
    let shown = versions(Some(("a\n", "b\n")), 2, 4);
    let comparison = flare_render::compare("a\n", "b\n", Duration::ZERO);
    let html = document(&plain(), "bo@example.com", &shown, Some(&comparison), None);
    assert!(
        html.contains("<p class=\"notice\">These versions differ too much to compare word by word, so changes are shown by line</p><p class=\"counts\">"),
        "{html}"
    );
    assert!(
        html.contains("aria-label=\"Markdown source compared by line\""),
        "{html}"
    );
}

#[test]
fn the_same_version_twice_says_so_and_offers_the_form_with_no_counts() {
    let html = document(
        &plain(),
        "bo@example.com",
        &versions(None, 3, 3),
        None,
        None,
    );
    assert!(html.contains("<h1>Compare versions</h1>"), "{html}");
    assert!(
        html.contains("<p>Version 3 and version 3 are the same version. Pick two different versions to compare.</p><form class=\"cmp-form\""),
        "{html}"
    );
    assert!(!html.contains("class=\"counts\""), "{html}");
}

#[test]
fn the_page_carries_the_deployments_brand_and_the_readers_theme_and_its_menu_returns_to_the_older_first_comparison()
 {
    let brand = Branding::new(Brand::default().with_name(BrandName::try_from("Acme").unwrap()));
    let look = Look {
        brand: &brand,
        theme: Theme::Light,
    };
    let html = document(&look, "bo@example.com", &versions(None, 2, 4), None, None);
    assert!(
        html.contains("<html lang=\"en\" data-theme=\"light\">"),
        "{html}"
    );
    assert!(
        html.contains("<title>Compare versions of Release &lt;notes&gt; - Acme</title>"),
        "{html}"
    );
    assert!(html.contains("<span class=\"brand\">Acme</span>"), "{html}");
    assert!(
        html.contains("<input type=\"hidden\" name=\"back\" value=\"/s/0123456789abcdef0123456789abcdef/compare?from=2&amp;to=4\">"),
        "{html}"
    );
    assert!(!html.contains("<script"), "{html}");
}

#[test]
fn the_page_loads_only_the_menus_script_when_the_build_embedded_it() {
    let shown = versions(Some(("a\n", "b\n")), 2, 4);
    let comparison = flare_render::compare("a\n", "b\n", BUDGET);
    for comparison in [Some(&comparison), None] {
        let html = document(
            &plain(),
            "bo@example.com",
            &shown,
            comparison,
            Some("menus-AbCd1234.js"),
        );
        assert!(
            html.contains(
                "<script type=\"module\" src=\"/flare/assets/menus-AbCd1234.js\"></script>\n</head>"
            ),
            "{html}"
        );
        assert_eq!(html.matches("<script").count(), 1, "{html}");
    }
}
