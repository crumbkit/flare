//! The Inbox page's markup, against artboard 05 of the signed mockup with
//! the agreed difference of no Search link. The Shared by me link follows
//! artboard 07 of the signed Flare page mockups.

use super::*;

#[test]
fn the_header_marks_the_inbox_as_the_current_page_beside_a_shared_by_me_link() {
    let html = document(
        &crate::appearance::plain(),
        "priya.nair@example.com",
        None,
        None,
    );
    let header = html
        .split_once("<header class=\"bar\">")
        .and_then(|(_, rest)| rest.split_once("</header>"))
        .map(|(header, _)| header)
        .unwrap();
    assert!(
        header.contains("<nav aria-label=\"Flare\"><a class=\"on\" href=\"/inbox\" aria-current=\"page\">Inbox <span class=\"count\" hidden></span></a><a href=\"/mine\">Shared by me</a></nav>"),
        "{header}"
    );
    assert!(header.contains(">PN</summary>"), "{header}");
    assert_eq!(header.matches("<a ").count(), 2, "{header}");
    assert!(!html.contains("Search"), "{html}");
}

#[test]
fn the_page_holds_the_heading_and_a_loading_line_where_its_script_draws() {
    let html = document(
        &crate::appearance::plain(),
        "priya.nair@example.com",
        None,
        None,
    );
    assert!(html.contains("<title>Inbox - flare</title>"));
    assert!(html.contains("<main class=\"screen\" id=\"inbox\">\n<div class=\"narrow\"><div class=\"page-head\"><h1>Inbox</h1><span class=\"muted status\">Loading the Inbox</span></div>"), "{html}");
    assert!(
        html.contains(
            "<p class=\"late\">The Inbox did not load. Reload the page to try again.</p>"
        )
    );
}

#[test]
fn the_page_loads_the_inbox_and_menus_scripts_when_the_build_embedded_them_and_no_script_otherwise()
{
    let built = document(
        &crate::appearance::plain(),
        "priya.nair@example.com",
        Some("inbox-AbCd1234.js"),
        Some("menus-EfGh5678.js"),
    );
    assert!(
        built.contains("<script type=\"module\" src=\"/flare/assets/inbox-AbCd1234.js\"></script>\n<script type=\"module\" src=\"/flare/assets/menus-EfGh5678.js\"></script>")
    );
    let unbuilt = document(
        &crate::appearance::plain(),
        "priya.nair@example.com",
        None,
        None,
    );
    assert!(!unbuilt.contains("<script"), "{unbuilt}");
}

#[test]
fn the_readers_name_is_escaped_in_the_header() {
    let html = document(&crate::appearance::plain(), "a<b>@example.com", None, None);
    assert!(html.contains("title=\"a&lt;b&gt;@example.com\""), "{html}");
    assert!(!html.contains("a<b>"), "{html}");
}
