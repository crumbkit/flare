//! The Shared by me page's markup, against artboards 01, 02, 03, 06 and 07
//! of the signed Flare page mockups.

use super::*;
use crate::sharing::{Owned, OwnedRow};

fn row(number: u32) -> OwnedRow {
    OwnedRow {
        id: format!("{number:032x}"),
        title: format!("Flare {number}"),
        html: false,
        version: 1,
        shared: 1_796_688_000,
    }
}

fn owned(total: usize, rows: Vec<OwnedRow>, next: Option<&str>) -> Owned {
    Owned {
        total,
        rows,
        next: next.map(str::to_owned),
    }
}

/// The page's header.
fn header(html: &str) -> &str {
    html.split_once("<header class=\"bar\">")
        .and_then(|(_, rest)| rest.split_once("</header>"))
        .map(|(header, _)| header)
        .unwrap()
}

#[test]
fn the_header_marks_shared_by_me_as_the_current_page_beside_the_inbox_link() {
    let html = document(
        &crate::appearance::plain(),
        "robin.ellis@example.org",
        &owned(1, vec![row(1)], None),
        ("/mine", None),
    );
    let header = header(&html);
    assert!(
        header.contains("<nav aria-label=\"Flare\"><a href=\"/inbox\">Inbox</a><a class=\"on\" href=\"/mine\" aria-current=\"page\">Shared by me</a></nav>"),
        "{header}"
    );
    assert!(header.contains(">RE</summary>"), "{header}");
    assert!(
        html.contains("<title>Shared by me - flare</title>"),
        "{html}"
    );
    assert!(html.contains("<body class=\"flare mine\">"), "{html}");
}

#[test]
fn a_first_page_counts_every_flare_and_links_the_next_50_after_its_cursor() {
    let rows = (0..50).map(row).collect();
    let html = document(
        &crate::appearance::plain(),
        "robin@example.org",
        &owned(120, rows, Some("c2.AbC-_9")),
        ("/mine", None),
    );
    assert!(
        html.contains("<div class=\"page-head\"><h1>Shared by me</h1><span class=\"muted\">You have shared 120 flares.</span></div>"),
        "{html}"
    );
    assert!(
        html.contains("<ul class=\"list\" aria-label=\"Flares you shared\">"),
        "{html}"
    );
    assert_eq!(html.matches("<li class=\"item\">").count(), 50);
    assert!(
        html.contains(
            "<a class=\"ghost more\" href=\"/mine?after=c2.AbC-_9\">Show the next 50</a>"
        ),
        "{html}"
    );
    assert!(!html.contains("<script"), "{html}");
}

#[test]
fn the_page_loads_the_menus_script_when_the_build_embedded_it() {
    let html = document(
        &crate::appearance::plain(),
        "robin@example.org",
        &owned(1, vec![row(1)], None),
        ("/mine", Some("menus-AbCd1234.js")),
    );
    assert!(
        html.contains(
            "<script type=\"module\" src=\"/flare/assets/menus-AbCd1234.js\"></script>\n</head>"
        ),
        "{html}"
    );
    assert_eq!(html.matches("<script").count(), 1, "{html}");
}

#[test]
fn a_last_page_has_no_link_to_a_next_page() {
    let rows = (100..120).map(row).collect();
    let html = document(
        &crate::appearance::plain(),
        "robin@example.org",
        &owned(120, rows, None),
        ("/mine", None),
    );
    assert_eq!(html.matches("<li class=\"item\">").count(), 20);
    assert!(!html.contains("Show the next 50"), "{html}");
    assert!(html.contains("You have shared 120 flares."), "{html}");
}

#[test]
fn a_row_links_the_title_and_names_the_format_the_latest_version_and_the_first_share_date() {
    let flare = OwnedRow {
        id: String::from("0123456789abcdef0123456789abcdef"),
        title: String::from("On-call handbook"),
        html: false,
        version: 7,
        // 21 November 2026, 23:30 UTC.
        shared: 1_795_303_800,
    };
    let page = OwnedRow {
        id: String::from("fedcba9876543210fedcba9876543210"),
        title: String::from("Pricing page copy"),
        html: true,
        version: 3,
        shared: 1_796_724_000,
    };
    let html = document(
        &crate::appearance::plain(),
        "robin@example.org",
        &owned(2, vec![flare, page], None),
        ("/mine", None),
    );
    assert!(
        html.contains("<li class=\"item\"><div class=\"item-main\"><a class=\"item-title\" href=\"/s/0123456789abcdef0123456789abcdef\">On-call handbook</a><div class=\"item-meta\"><span class=\"chip\">Markdown</span><span>version 7</span></div></div><div class=\"item-side\">first shared <time datetime=\"2026-11-21T23:30:00Z\" data-form=\"short\">21 Nov 2026</time></div></li>"),
        "{html}"
    );
    assert!(
        html.contains("<span class=\"chip\">HTML</span><span>version 3</span>"),
        "{html}"
    );
    assert!(html.contains("You have shared 2 flares."), "{html}");
}

#[test]
fn one_flare_is_counted_in_the_singular() {
    let html = document(
        &crate::appearance::plain(),
        "robin@example.org",
        &owned(1, vec![row(1)], None),
        ("/mine", None),
    );
    assert!(html.contains("You have shared 1 flare."), "{html}");
}

#[test]
fn an_owner_of_no_flare_sees_the_empty_message_and_the_share_command_and_no_count() {
    let html = document(
        &crate::appearance::plain(),
        "robin@example.org",
        &owned(0, Vec::new(), None),
        ("/mine", None),
    );
    assert!(
        html.contains("<div class=\"page-head\"><h1>Shared by me</h1></div><p>You have not shared a flare yet.</p><pre class=\"cmd\">flare share &lt;file&gt; --with &lt;address&gt;</pre>"),
        "{html}"
    );
    assert!(!html.contains("You have shared"), "{html}");
    assert!(!html.contains("<ul"), "{html}");
}

#[test]
fn titles_and_the_readers_name_are_escaped() {
    let mut flare = row(1);
    flare.title = String::from("<b>Bold</b> & plain");
    let html = document(
        &crate::appearance::plain(),
        "a<b>@example.org",
        &owned(1, vec![flare], None),
        ("/mine", None),
    );
    assert!(
        html.contains("&lt;b&gt;Bold&lt;/b&gt; &amp; plain"),
        "{html}"
    );
    assert!(html.contains("title=\"a&lt;b&gt;@example.org\""), "{html}");
    assert!(!html.contains("<b>Bold"), "{html}");
}
