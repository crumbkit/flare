//! The reading page's markup, against artboards 01, 03 and 04 of the signed
//! mockup with the agreed differences: an Inbox link with no count, no
//! Search link, and the foot of the get flare badge mockup. The Shared by
//! me link follows artboard 07 of the signed Flare page mockups, and the
//! version picker and the older-version banner follow artboards 08, 09 and
//! 15.

use super::*;

fn reading() -> Reading {
    Reading {
        id: String::from("0123456789abcdef0123456789abcdef"),
        comments: Some(Count {
            comments: 3,
            replies: 0,
        }),
        title: String::from("Weather holds for the island ferry"),
        owner: String::from("ana.okafor@example.com"),
        own: false,
        with: None,
        asked: Vec::new(),
        version: 3,
        latest: 3,
        published: 1_795_219_200,
        markdown: String::from("A sailing is held.\n"),
        html: false,
        images: flare_render::ImageSources::none(),
        badge: None,
        responses: Some(ResponseCount {
            shown: 0,
            more: false,
        }),
        head: Some(String::from("fc1.AAAAAAAAACo")),
        identity: "email",
    }
}

/// The entry files of a build that embedded the bundle.
const BUILT: Entries<'static> = Entries {
    reading: Some("reading-AbCd1234.js"),
    comments: Some("comments-EfGh5678.js"),
    seen: Some("seen-IjKl9012.js"),
    menus: Some("menus-MnOp3456.js"),
    sharing: Some("sharing-QrSt7890.js"),
};

fn page(reading: &Reading, markdown: &str, script: Option<&str>) -> String {
    let article = flare_render::article(markdown, &flare_render::ImageSources::none()).unwrap();
    let entries = Entries {
        reading: script,
        comments: None,
        seen: None,
        menus: None,
        sharing: None,
    };
    document(
        (&crate::appearance::plain(), reading),
        "priya.nair@example.com",
        &article,
        entries,
    )
}

fn built(reading: &Reading, markdown: &str) -> String {
    let article = flare_render::article(markdown, &flare_render::ImageSources::none()).unwrap();
    document(
        (&crate::appearance::plain(), reading),
        "priya.nair@example.com",
        &article,
        BUILT,
    )
}

#[test]
fn the_header_holds_the_flare_name_an_inbox_link_with_no_count_a_shared_by_me_link_and_the_readers_initials()
 {
    let html = page(&reading(), "Text.\n", None);
    let header = html
        .split_once("<header class=\"bar\">")
        .and_then(|(_, rest)| rest.split_once("</header>"))
        .map(|(header, _)| header)
        .unwrap();
    assert!(
        header.contains("<span class=\"brand\">flare</span>"),
        "{header}"
    );
    assert!(header.contains(">PN</summary>"), "{header}");
    assert!(
        header.contains("<nav aria-label=\"Flare\"><a href=\"/inbox\">Inbox</a><a href=\"/mine\">Shared by me</a></nav>"),
        "{header}"
    );
    assert!(!header.contains("count"), "{header}");
    assert!(!header.contains("aria-current"), "{header}");
    assert!(!html.contains("Search"), "{html}");
}

#[test]
fn a_page_with_a_head_names_its_seen_marker_and_loads_the_seen_script_and_one_without_does_neither()
{
    let marked = built(&reading(), "Text.\n");
    assert!(
        marked.contains("<body class=\"flare reading\" data-seen-flare=\"0123456789abcdef0123456789abcdef\" data-seen-cursor=\"fc1.AAAAAAAAACo\" data-seen-version=\"3\">"),
        "{marked}"
    );
    assert!(marked.contains("src=\"/flare/assets/seen-IjKl9012.js\""));
    let unmarked = built(
        &Reading {
            head: None,
            ..reading()
        },
        "Text.\n",
    );
    assert!(
        unmarked.contains("<body class=\"flare reading\">"),
        "{unmarked}"
    );
    assert!(!unmarked.contains("data-seen"), "{unmarked}");
    assert!(!unmarked.contains("seen-IjKl9012.js"), "{unmarked}");
}

#[test]
fn the_line_under_the_header_names_who_shared_it_with_whom_the_version_and_the_date() {
    let html = page(&reading(), "Text.\n", None);
    assert!(
        html.contains("Shared by <b>ana.okafor@example.com</b> with you"),
        "{html}"
    );
    assert!(html.contains("version 3"), "{html}");
    assert!(html.contains(">21 Nov 2026</time>"), "{html}");
    assert!(html.contains(">AO</span>"), "{html}");
    assert!(!html.contains("response"), "{html}");
    let line = html.find("class=\"share-meta\"").unwrap();
    let title = html
        .find("<h1>Weather holds for the island ferry</h1>")
        .unwrap();
    assert!(line < title);
}

#[test]
fn the_owner_sees_the_people_the_share_is_granted_to() {
    let mut owned = reading();
    owned.own = true;
    owned.with = Some(vec![
        String::from("bob@example.com"),
        String::from("carol@example.com"),
    ]);
    let html = page(&owned, "Text.\n", None);
    assert!(html.contains("Shared by you with <span class=\"mono\">bob@example.com</span>, <span class=\"mono\">carol@example.com</span>"), "{html}");
    owned.with = Some(Vec::new());
    assert!(page(&owned, "Text.\n", None).contains("Shared by you with no one yet"));
}

#[test]
fn the_title_owner_and_grantees_are_escaped() {
    let mut hostile = reading();
    hostile.title = String::from("<script>alert(1)</script>");
    hostile.owner = String::from("\"><img src=x>@example.com");
    hostile.with = Some(vec![String::from("<b>@example.com")]);
    let html = page(&hostile, "Text.\n", None);
    assert!(!html.contains("<script>alert"), "{html}");
    assert!(!html.contains("<img"), "{html}");
    assert!(!html.contains("<b>@"), "{html}");
}

#[test]
fn every_page_loads_the_comments_seen_and_menus_entries_and_only_a_page_with_code_loads_the_reading_entry()
 {
    let reading_tag = "<script type=\"module\" src=\"/flare/assets/reading-AbCd1234.js\"></script>";
    let comments_tag =
        "<script type=\"module\" src=\"/flare/assets/comments-EfGh5678.js\"></script>";
    let seen_tag = "<script type=\"module\" src=\"/flare/assets/seen-IjKl9012.js\"></script>";
    let menus_tag = "<script type=\"module\" src=\"/flare/assets/menus-MnOp3456.js\"></script>";
    let html = built(&reading(), "```rust\nfn x() {}\n```\n");
    assert!(html.contains(menus_tag), "{html}");
    assert!(html.contains(reading_tag), "{html}");
    assert!(html.contains(comments_tag), "{html}");
    assert!(html.contains(seen_tag), "{html}");
    // The server draws a diagram, so a page whose only blocks are diagrams
    // loads the comments and seen entries alone.
    for markdown in [
        "Text and a table.\n\n| a |\n|---|\n| 1 |\n",
        "```mermaid\npie\n  \"a\" : 1\n```\n\n```mermaid\nflowchart LR\n  a --> b\n```\n",
    ] {
        let plain = built(&reading(), markdown);
        assert!(plain.contains(comments_tag), "{plain}");
        assert!(plain.contains(seen_tag), "{plain}");
        assert!(!plain.contains("reading-AbCd1234.js"), "{plain}");
        assert!(plain.contains(menus_tag), "{plain}");
        assert_eq!(plain.matches("<script").count(), 3, "{plain}");
    }
    let unbuilt = page(&reading(), "```rust\nfn x() {}\n```\n", None);
    assert!(!unbuilt.contains("<script"), "{unbuilt}");
}

#[test]
fn a_page_lets_scripts_run_only_when_it_loads_one() {
    let code = flare_render::article(
        "```rust\nfn x() {}\n```\n",
        &flare_render::ImageSources::none(),
    )
    .unwrap();
    let plain = flare_render::article("Text.\n", &flare_render::ImageSources::none()).unwrap();
    let shown = reading();
    assert!(loads_script(&shown, &plain, BUILT));
    assert!(loads_script(&shown, &code, BUILT));
    let unbuilt = Entries {
        reading: None,
        comments: None,
        seen: None,
        menus: None,
        sharing: None,
    };
    assert!(!loads_script(&shown, &code, unbuilt));
    let reading_only = Entries {
        reading: Some("reading-AbCd1234.js"),
        comments: None,
        seen: None,
        menus: None,
        sharing: None,
    };
    assert!(!loads_script(&shown, &plain, reading_only));
    assert!(loads_script(&shown, &code, reading_only));
}

/// The comments section, from its opening tag to its closing one.
fn section(html: &str) -> &str {
    html.split_once("<section id=\"comments\"")
        .and_then(|(_, rest)| rest.split_once("</section>"))
        .map(|(section, _)| section)
        .unwrap()
}

#[test]
fn the_comments_section_follows_the_article_and_names_the_share_its_version_and_its_owner() {
    let html = built(&reading(), "Text.\n");
    let section = section(&html);
    assert!(
        section.starts_with(" class=\"comments\" aria-labelledby=\"comments-heading\" data-flare=\"0123456789abcdef0123456789abcdef\" data-version=\"3\" data-owner=\"ana.okafor@example.com\">"),
        "{section}"
    );
    assert!(
        section.contains("<h2 id=\"comments-heading\">Comments</h2>"),
        "{section}"
    );
    assert!(section.contains(">Loading comments</span>"), "{section}");
    assert!(
        section.contains(
            "<p class=\"late\">The comments did not load. Reload the page to try again.</p>"
        ),
        "{section}"
    );
    let article = html.find("</article>").unwrap();
    let comments = html.find("<section id=\"comments\"").unwrap();
    let foot = html.find("<footer class=\"share-foot\">").unwrap();
    assert!(article < comments && comments < foot, "{html}");
}

#[test]
fn the_line_under_the_title_counts_comments_and_replies_as_the_section_heading_does() {
    let mut counted = reading();
    let chip = |html: &str| {
        html.split_once("<a class=\"chip\" href=\"#comments\">")
            .and_then(|(_, rest)| rest.split_once("</a>"))
            .map(|(text, _)| text.to_owned())
    };
    for (comments, replies, text) in [
        (3, 0, "3 comments"),
        (2, 2, "2 comments, 2 replies"),
        (1, 1, "1 comment, 1 reply"),
        (1, 0, "1 comment"),
        (0, 0, "No comments"),
    ] {
        counted.comments = Some(Count { comments, replies });
        assert_eq!(
            chip(&built(&counted, "Text.\n")).as_deref(),
            Some(text),
            "{comments} and {replies}"
        );
    }
    counted.comments = None;
    assert_eq!(chip(&built(&counted, "Text.\n")), None);
    let html = built(&reading(), "Text.\n");
    let meta = html.find("class=\"share-meta\"").unwrap();
    let count = html.find("class=\"chip\"").unwrap();
    let title = html.find("<h1>").unwrap();
    assert!(meta < count && count < title, "{html}");
}

#[test]
fn the_section_escapes_the_share_and_the_owner() {
    let mut hostile = reading();
    hostile.id = String::from("\"><script>x</script>");
    hostile.owner = String::from("\"><img src=x>@example.com");
    let html = built(&hostile, "Text.\n");
    assert!(!html.contains("<script>x"), "{html}");
    assert!(!html.contains("<img"), "{html}");
}

#[test]
fn initials_come_from_the_first_two_words_of_the_local_part() {
    assert_eq!(initials("priya.nair@example.com"), "PN");
    assert_eq!(initials("ana_okafor@example.com"), "AO");
    assert_eq!(initials("bob@example.com"), "BO");
    assert_eq!(initials("x@example.com"), "X");
    assert_eq!(initials("@example.com"), "?");
}

#[test]
fn the_line_names_the_date_of_the_version_as_a_short_time_element() {
    let mut late = reading();
    late.published = 1_795_303_800;
    let html = page(&late, "Text.\n", None);
    assert!(
        html.contains(" \u{b7} <time datetime=\"2026-11-21T23:30:00Z\" data-form=\"short\">21 Nov 2026</time></span></div>"),
        "{html}"
    );
}

/// The page's foot, from its opening tag to its closing one.
fn foot(html: &str) -> &str {
    html.split_once("<footer class=\"share-foot\">")
        .and_then(|(_, rest)| rest.split_once("</footer>"))
        .map(|(foot, _)| foot)
        .unwrap()
}

#[test]
fn a_reader_who_has_never_shared_sees_the_note_and_the_get_flare_link_below_the_article() {
    let mut badged = reading();
    badged.badge = Some(String::from("https://example.com/flare"));
    let html = page(&badged, "Text.\n", None);
    let foot = foot(&html);
    assert!(
        foot.contains("<span class=\"note\">Shared with Flare</span>"),
        "{foot}"
    );
    assert!(foot.contains("<a class=\"badge\" href=\"https://example.com/flare\" target=\"_blank\" rel=\"noopener noreferrer\" aria-label=\"Get Flare, opens in a new tab\">"), "{foot}");
    assert!(foot.contains("<svg"), "{foot}");
    assert!(
        foot.contains(">Get Flare<span class=\"arr\" aria-hidden=\"true\">\u{2197}</span></a>"),
        "{foot}"
    );
    let article = html.find("</article>").unwrap();
    let footer = html.find("<footer class=\"share-foot\">").unwrap();
    assert!(article < footer);
}

#[test]
fn a_page_with_no_get_flare_address_shows_the_note_and_no_link() {
    let html = page(&reading(), "Text.\n", None);
    let foot = foot(&html);
    assert!(foot.contains("Shared with Flare"), "{foot}");
    assert!(!foot.contains("<a "), "{foot}");
    assert!(!html.contains("Get Flare"), "{html}");
}

#[test]
fn the_get_flare_address_is_escaped_in_the_link() {
    let mut hostile = reading();
    hostile.badge = Some(String::from(
        "https://example.com/flare?a=\"><script>x</script>&b=1",
    ));
    let html = page(&hostile, "Text.\n", None);
    assert!(!html.contains("<script>x"), "{html}");
    assert!(
        foot(&html).contains(
            "href=\"https://example.com/flare?a=&quot;&gt;&lt;script&gt;x&lt;/script&gt;&amp;b=1\""
        ),
        "{html}"
    );
}

#[test]
fn an_html_share_page_holds_the_frame_in_place_of_the_article_and_loads_only_the_comments_and_menus_entries()
 {
    let mut html = reading();
    html.html = true;
    html.markdown = String::new();
    let frame = "<iframe sandbox=\"allow-scripts\" src=\"https://content.example/v/t\"></iframe>";
    let entries = Entries {
        reading: Some("reading.js"),
        comments: Some("comments.js"),
        seen: None,
        menus: Some("menus.js"),
        sharing: None,
    };
    let page = framed_document(
        (&crate::appearance::plain(), &html),
        "bo@example.com",
        frame,
        entries,
    );
    assert!(page.contains(frame), "{page}");
    assert!(page.contains("/flare/assets/comments.js"), "{page}");
    assert!(page.contains("/flare/assets/menus.js"), "{page}");
    assert!(!page.contains("reading.js"), "{page}");
    assert!(
        page.contains("<h1>Weather holds for the island ferry</h1>"),
        "{page}"
    );
    assert!(page.contains("id=\"comments\""), "{page}");
}

/// The text of the chip that links to `section`, when the page has one.
fn chip<'a>(html: &'a str, section: &str) -> Option<&'a str> {
    html.split_once(&format!("<a class=\"chip\" href=\"#{section}\">"))
        .and_then(|(_, rest)| rest.split_once("</a>"))
        .map(|(text, _)| text)
}

fn with_responses(shown: usize, more: bool) -> Reading {
    let mut responded = reading();
    responded.responses = Some(ResponseCount { shown, more });
    responded
}

#[test]
fn the_line_under_the_title_counts_the_responses_beside_the_comments_and_links_to_their_section() {
    for (shown, more, text) in [
        (1, false, "1 response"),
        (3, false, "3 responses"),
        (50, true, "50+ responses"),
    ] {
        let html = built(&with_responses(shown, more), "Text.\n");
        assert_eq!(chip(&html, "responses"), Some(text), "{html}");
        let comments = html.find("href=\"#comments\"").unwrap();
        let responses = html.find("href=\"#responses\"").unwrap();
        assert!(comments < responses, "{html}");
    }
    let none = built(&with_responses(0, false), "Text.\n");
    assert_eq!(chip(&none, "responses"), None, "{none}");
    let unknown = built(
        &Reading {
            responses: None,
            ..reading()
        },
        "Text.\n",
    );
    assert_eq!(chip(&unknown, "responses"), None, "{unknown}");
}

/// The responses section, from its opening tag to its closing one.
fn responses_section(html: &str) -> Option<&str> {
    html.split_once("<section id=\"responses\"")
        .and_then(|(_, rest)| rest.split_once("</section>"))
        .map(|(section, _)| section)
}

#[test]
fn the_responses_section_sits_between_the_article_and_the_comments_and_names_the_flare() {
    let html = built(&with_responses(2, false), "Text.\n");
    let section = responses_section(&html).unwrap();
    assert!(
        section.starts_with(" class=\"responses\" aria-labelledby=\"responses-heading\" data-flare=\"0123456789abcdef0123456789abcdef\">"),
        "{section}"
    );
    assert!(
        section.contains("<h2 id=\"responses-heading\">Responses</h2>"),
        "{section}"
    );
    assert!(section.contains(">Loading responses</span>"), "{section}");
    assert!(
        section.contains(
            "<p class=\"late\">The responses did not load. Reload the page to try again.</p>"
        ),
        "{section}"
    );
    let article = html.find("</article>").unwrap();
    let responses = html.find("<section id=\"responses\"").unwrap();
    let comments = html.find("<section id=\"comments\"").unwrap();
    assert!(article < responses && responses < comments, "{html}");
}

#[test]
fn a_page_with_no_response_the_reader_can_open_has_no_responses_section() {
    let none = built(&with_responses(0, false), "Text.\n");
    assert_eq!(responses_section(&none), None, "{none}");
    // Hidden responses that fill the first read leave the section for the
    // script, which reads on.
    let unread = built(&with_responses(0, true), "Text.\n");
    assert!(responses_section(&unread).is_some(), "{unread}");
    assert_eq!(chip(&unread, "responses"), None, "{unread}");
    let shown = built(&with_responses(1, false), "Text.\n");
    assert!(responses_section(&shown).is_some(), "{shown}");
}

#[test]
fn a_page_whose_responses_did_not_load_keeps_the_section_for_its_script_to_try_again() {
    let unknown = Reading {
        responses: None,
        ..reading()
    };
    let html = built(&unknown, "Text.\n");
    assert!(responses_section(&html).is_some(), "{html}");
}

#[test]
fn an_html_share_page_has_no_responses_section() {
    let mut html_share = with_responses(2, false);
    html_share.html = true;
    let page = framed_document(
        (&crate::appearance::plain(), &html_share),
        "bo@example.com",
        "<iframe></iframe>",
        BUILT,
    );
    assert_eq!(responses_section(&page), None, "{page}");
    assert_eq!(chip(&page, "responses"), None, "{page}");
}

/// The Share placeholder in the header, when the page holds one.
fn share_slot(html: &str) -> Option<&str> {
    let start = html.find("<span class=\"share-slot\"")?;
    let length = html[start..].find("</span>")?;
    Some(&html[start..start + length])
}

#[test]
fn the_owner_and_an_admin_get_a_share_placeholder_and_the_sharing_script_and_a_reader_gets_neither()
{
    let owner = Reading {
        own: true,
        with: Some(Vec::new()),
        ..reading()
    };
    let admin = Reading {
        own: false,
        with: Some(vec![String::from("bo@example.com")]),
        ..reading()
    };
    for (who, shown) in [("owner", &owner), ("admin", &admin)] {
        let html = built(shown, "Text.\n");
        let slot = share_slot(&html).unwrap_or_else(|| panic!("{who}: {html}"));
        assert!(
            slot.contains("data-share-flare=\"0123456789abcdef0123456789abcdef\""),
            "{who}: {slot}"
        );
        assert!(
            slot.contains("data-share-title=\"Weather holds for the island ferry\""),
            "{who}: {slot}"
        );
        assert!(
            slot.contains("data-share-identity=\"email\""),
            "{who}: {slot}"
        );
        assert!(
            slot.contains(&format!("data-share-own=\"{}\"", shown.own)),
            "{who}: {slot}"
        );
        assert!(
            html.contains("/flare/assets/sharing-QrSt7890.js"),
            "{who}: {html}"
        );
        let framed = framed_document(
            (&crate::appearance::plain(), shown),
            "bo@example.com",
            "<iframe></iframe>",
            BUILT,
        );
        assert!(share_slot(&framed).is_some(), "{who}: {framed}");
        assert!(
            framed.contains("/flare/assets/sharing-QrSt7890.js"),
            "{who}: {framed}"
        );
    }
    let reader = built(&reading(), "Text.\n");
    assert_eq!(share_slot(&reader), None, "{reader}");
    assert!(!reader.contains("sharing-QrSt7890.js"), "{reader}");
}

#[test]
fn a_username_deployment_names_its_identifier_kind_on_the_share_placeholder() {
    let owner = Reading {
        own: true,
        with: Some(Vec::new()),
        identity: "username",
        ..reading()
    };
    let html = built(&owner, "Text.\n");
    assert!(
        share_slot(&html).is_some_and(|slot| slot.contains("data-share-identity=\"username\"")),
        "{html}"
    );
}

/// The reading of version `version` of a share whose latest is `latest`.
fn versioned(version: u32, latest: u32) -> Reading {
    Reading {
        version,
        latest,
        ..reading()
    }
}

/// The version picker, from its opening tag to its closing one.
fn picker(html: &str) -> Option<&str> {
    html.split_once("<details class=\"picker\">")
        .and_then(|(_, rest)| rest.split_once("</details>"))
        .map(|(picker, _)| picker)
}

#[test]
fn a_share_with_one_version_shows_plain_version_text_and_no_picker() {
    let html = page(&versioned(1, 1), "Text.\n", None);
    assert!(
        html.contains("<span>\u{b7} version 1 \u{b7} <time"),
        "{html}"
    );
    assert_eq!(picker(&html), None, "{html}");
    let many = page(&versioned(1, 2), "Text.\n", None);
    assert!(picker(&many).is_some(), "{many}");
}

#[test]
fn the_picker_lists_every_version_newest_first_and_marks_the_shown_one_and_the_latest() {
    let html = page(&versioned(2, 4), "Text.\n", None);
    let picker = picker(&html).unwrap();
    let id = "0123456789abcdef0123456789abcdef";
    assert_eq!(
        picker,
        format!(
            "<summary>version 2</summary><ul class=\"vlist\" aria-label=\"Versions\"><li><a href=\"/s/{id}\"><span>Version 4</span><span class=\"tag\">latest</span></a></li><li><a href=\"/s/{id}?version=3\"><span>Version 3</span></a></li><li><a href=\"/s/{id}?version=2\" aria-current=\"page\"><span>Version 2</span><span class=\"tag\">shown</span></a></li><li><a href=\"/s/{id}?version=1\"><span>Version 1</span></a></li></ul>"
        )
    );
    let latest = page(&versioned(4, 4), "Text.\n", None);
    assert!(
        latest.contains(&format!(
            "<a href=\"/s/{id}\" aria-current=\"page\"><span>Version 4</span><span class=\"tag\">latest \u{b7} shown</span></a>"
        )),
        "{latest}"
    );
}

#[test]
fn an_older_version_carries_the_banner_above_the_line_and_the_latest_carries_none() {
    let html = page(&versioned(2, 4), "Text.\n", None);
    let id = "0123456789abcdef0123456789abcdef";
    assert!(
        html.contains(&format!(
            "<article class=\"doc\">\n<div class=\"older\" role=\"note\"><span>You are reading version 2. The latest is version 4.</span><span class=\"row\"><a href=\"/s/{id}\">Read the latest</a><a href=\"/s/{id}/compare?from=2&amp;to=4\">Compare with the latest</a></span></div>\n<div class=\"share-meta\">"
        )),
        "{html}"
    );
    let latest = page(&versioned(4, 4), "Text.\n", None);
    assert!(!latest.contains("class=\"older\""), "{latest}");
    assert!(!latest.contains("You are reading"), "{latest}");
}

#[test]
fn an_older_version_of_an_html_share_offers_the_latest_and_no_comparison() {
    let mut older = versioned(1, 2);
    older.html = true;
    let page = framed_document(
        (&crate::appearance::plain(), &older),
        "bo@example.com",
        "<iframe></iframe>",
        BUILT,
    );
    assert!(
        page.contains("You are reading version 1. The latest is version 2."),
        "{page}"
    );
    assert!(page.contains(">Read the latest</a>"), "{page}");
    assert!(!page.contains("/compare"), "{page}");
    assert!(picker(&page).is_some(), "{page}");
}

/// Writes the reading page of the browser tests' version 2 with
/// `FLARE_RECORD` set, and otherwise checks that the page is unchanged. The
/// comments tests read their recorded anchors from this page.
#[test]
fn the_recorded_page_is_the_reading_page_of_its_markdown() {
    let fixtures = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../ui/flare/tests/fixtures/document"
    );
    let markdown = std::fs::read_to_string(format!("{fixtures}/version-2.md")).unwrap();
    let shown = Reading {
        version: 2,
        latest: 2,
        ..reading()
    };
    let page = page(&shown, &markdown, None);
    let path = format!("{fixtures}/recorded-page.html");
    if std::env::var_os("FLARE_RECORD").is_some() {
        std::fs::write(&path, &page).unwrap();
    }
    assert_eq!(std::fs::read_to_string(path).unwrap(), page);
}
