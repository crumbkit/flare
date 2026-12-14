//! Unit tests of the hosted pages' header: the brand, the header links and
//! the appearance menu.

use super::header;
use crate::appearance::{Look, Theme};
use crate::brand::{Brand, BrandLink, BrandName, Branding, Logo};

const NAV: &str = "<a href=\"/inbox\">Inbox</a>";
const SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg"></svg>"#;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

fn look(brand: &Branding, theme: Theme) -> Look<'_> {
    Look { brand, theme }
}

#[test]
fn an_unbranded_header_names_flare_and_has_no_logo_or_site_links() {
    let brand = Branding::default();
    let html = header(
        &look(&brand, Theme::System),
        "robin@example.org",
        NAV,
        "/inbox",
    );
    assert!(
        html.starts_with("<header class=\"bar\"><div class=\"row\"><span class=\"brand\">flare</span><nav aria-label=\"Flare\"><a href=\"/inbox\">Inbox</a></nav></div>"),
        "{html}"
    );
    assert!(!html.contains("<img"));
    assert!(!html.contains("Site links"));
    assert!(!html.contains("links-menu"));
}

#[test]
fn the_readers_initials_open_a_menu_naming_them_with_three_choices_that_post_the_page_to_return_to()
{
    let brand = Branding::default();
    let html = header(
        &look(&brand, Theme::System),
        "robin@example.org",
        NAV,
        "/s/abc?v=2",
    );
    assert!(html.contains("<details class=\"appearance\"><summary class=\"who\" title=\"robin@example.org\"><span class=\"visually-hidden\">Signed in as robin@example.org: </span>RO</summary>"), "{html}");
    assert!(html.contains(
        "<div class=\"lab\">Signed in as</div><div class=\"id\">robin@example.org</div>"
    ));
    assert!(html.contains("<form method=\"post\" action=\"/flare/appearance\"><input type=\"hidden\" name=\"back\" value=\"/s/abc?v=2\">"));
    assert!(html.contains("<button type=\"submit\" name=\"appearance\" value=\"system\" aria-pressed=\"true\">System <span aria-hidden=\"true\">\u{2713}</span></button>"), "{html}");
    assert!(html.contains("<button type=\"submit\" name=\"appearance\" value=\"light\" aria-pressed=\"false\">Light</button>"));
    assert!(html.contains("<button type=\"submit\" name=\"appearance\" value=\"dark\" aria-pressed=\"false\">Dark</button>"));
}

#[test]
fn the_chosen_theme_is_the_pressed_choice() {
    let brand = Branding::default();
    let html = header(
        &look(&brand, Theme::Dark),
        "robin@example.org",
        NAV,
        "/inbox",
    );
    assert!(html.contains(
        "value=\"dark\" aria-pressed=\"true\">Dark <span aria-hidden=\"true\">\u{2713}</span>"
    ));
    assert!(html.contains("value=\"system\" aria-pressed=\"false\">System</button>"));
}

#[test]
fn a_return_path_and_a_reader_are_escaped() {
    let brand = Branding::default();
    let html = header(
        &look(&brand, Theme::System),
        "a\"<b>@example.org",
        NAV,
        "/s/x?a=\"><script>",
    );
    assert!(!html.contains("<script>"));
    assert!(!html.contains("<b>"));
    assert!(html.contains("value=\"/s/x?a=&quot;&gt;&lt;script&gt;\""));
}

#[test]
fn a_branded_header_shows_the_logo_24px_high_beside_the_escaped_name() {
    let brand = Branding::new(
        Brand::default()
            .with_name(BrandName::try_from("Acme & <Research>").unwrap())
            .with_logo(Logo::try_from(SVG.to_vec()).unwrap()),
    );
    let (logo, _) = brand.logo_names();
    let html = header(
        &look(&brand, Theme::System),
        "robin@example.org",
        NAV,
        "/inbox",
    );
    assert!(html.contains(&format!(
        "<span class=\"brand\"><img class=\"logo logo-light\" src=\"/flare/assets/{}\" alt=\"\" height=\"24\">Acme &amp; &lt;Research&gt;</span>",
        logo.unwrap()
    )), "{html}");
    assert!(!html.contains("logo-dark"));
}

#[test]
fn a_dark_logo_follows_the_light_one_in_the_header() {
    let brand = Branding::new(
        Brand::default()
            .with_logo(Logo::try_from(PNG.to_vec()).unwrap())
            .with_logo_dark(Logo::try_from(SVG.to_vec()).unwrap()),
    );
    let (light, dark) = brand.logo_names();
    let html = header(
        &look(&brand, Theme::System),
        "robin@example.org",
        NAV,
        "/inbox",
    );
    assert!(html.contains(&format!(
        "<img class=\"logo logo-light\" src=\"/flare/assets/{}\" alt=\"\" height=\"24\"><img class=\"logo logo-dark\" src=\"/flare/assets/{}\" alt=\"\" height=\"24\">flare",
        light.unwrap(),
        dark.unwrap()
    )), "{html}");
}

#[test]
fn site_links_follow_the_brand_in_a_nav_and_again_in_a_links_menu_for_a_phone() {
    let links = vec![
        BrandLink::new("Handbook", "https://handbook.example.com/", false).unwrap(),
        BrandLink::new(
            "Status & <uptime>",
            "https://status.example.com/?a=1&b=\"2\"",
            true,
        )
        .unwrap(),
    ];
    let brand = Branding::new(Brand::default().with_links(links).unwrap());
    let html = header(
        &look(&brand, Theme::System),
        "robin@example.org",
        NAV,
        "/inbox",
    );
    let anchors = "<a href=\"https://handbook.example.com/\">Handbook</a><a href=\"https://status.example.com/?a=1&amp;b=%222%22\" target=\"_blank\" rel=\"noopener noreferrer\">Status &amp; &lt;uptime&gt;<span class=\"ext\" aria-hidden=\"true\"> \u{2197}</span><span class=\"visually-hidden\">, opens in a new tab</span></a>";
    assert!(html.contains(&format!(
        "<span class=\"brand\">flare</span><nav class=\"links\" aria-label=\"Site links\">{anchors}</nav><details class=\"links-menu\"><summary>Links</summary><div class=\"menu\">{anchors}</div></details><nav aria-label=\"Flare\">"
    )), "{html}");
}
