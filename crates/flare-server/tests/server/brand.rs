//! A deployment's brand and the reader's appearance on a running server:
//! the brand's name, logo, links and accent on the hosted pages, the
//! stylesheet's address and rules, the logo files' headers, the
//! `POST /flare/appearance` route, and the theme each page and a board
//! page's frame are drawn in.

use crate::api::Api;
use crate::harness::{PAGE, Reply, Server, unescape};
use flare_server::{Accent, Brand, BrandLink, BrandName, Logo};

const SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect width="24" height="24" rx="5" fill="#2b7a63"/></svg>"##;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

/// The Acme brand of the mockup's artboards 24 to 27.
fn acme() -> Brand {
    Brand::default()
        .with_name(BrandName::try_from("Acme Research").unwrap())
        .with_logo(Logo::try_from(PNG.to_vec()).unwrap())
        .with_logo_dark(Logo::try_from(SVG.to_vec()).unwrap())
        .with_accent(Accent::try_from("#2b7a63").unwrap())
        .with_links(vec![
            BrandLink::new("Handbook", "https://handbook.example.com/", false).unwrap(),
            BrandLink::new("Status", "https://status.example.com/", true).unwrap(),
            BrandLink::new("Help", "https://help.example.com/", false).unwrap(),
        ])
        .unwrap()
}

/// The `src` of each logo image on `page`.
fn logos(page: &str) -> Vec<String> {
    page.split("<img class=\"logo ")
        .skip(1)
        .filter_map(|rest| rest.split_once("src=\"").map(|(_, at)| at))
        .filter_map(|at| at.split_once('"').map(|(src, _)| src.to_owned()))
        .collect()
}

/// The stylesheet's address on `page`.
fn stylesheet(page: &str) -> String {
    let (_, rest) = page
        .split_once("<link rel=\"stylesheet\" href=\"")
        .unwrap_or_else(|| panic!("no stylesheet link in {page}"));
    rest.split_once('"').unwrap().0.to_owned()
}

/// A same-origin form post of `pairs` to `/flare/appearance`.
async fn choose(api: &Api, pairs: &[(&str, &str)]) -> Reply {
    let pairs: Vec<(String, String)> = pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    api.hosted
        .request("POST", "/flare/appearance")
        .same_origin()
        .form(&pairs)
        .send()
        .await
}

#[tokio::test]
async fn an_unbranded_site_names_flare_links_the_plain_stylesheet_and_shows_no_logo_or_site_links()
{
    let api = Api::start().await;
    let alice = api.session("alice").await;
    for path in ["/inbox", "/mine"] {
        let page = api.hosted.get(path).cookie(&alice).send().await;
        assert_eq!(page.status, 200, "{path}: {}", page.body);
        assert!(page.body.contains("<html lang=\"en\">"), "{path}");
        assert!(page.body.contains(" - flare</title>"), "{path}");
        assert_eq!(stylesheet(&page.body), "/flare/style.css");
        assert!(page.body.contains("<span class=\"brand\">flare</span>"));
        assert!(logos(&page.body).is_empty());
        assert!(!page.body.contains("Site links"));
    }
}

#[tokio::test]
async fn a_branded_site_shows_its_name_logos_and_links_on_every_hosted_page_and_problem_page() {
    let api = Api::start_with(|app| app.with_brand(acme())).await;
    let token = api.token_for("alice").await;
    let id = api
        .share(&token, "Release notes for 0.9", &["bob@example.com"], &[])
        .await;
    let bob = api.session("bob").await;
    for path in [
        format!("/s/{id}"),
        String::from("/inbox"),
        String::from("/mine"),
    ] {
        let page = api.hosted.get(&path).cookie(&bob).send().await;
        assert_eq!(page.status, 200, "{path}: {}", page.body);
        assert!(page.body.contains(" - Acme Research</title>"), "{path}");
        assert!(page.body.contains("Acme Research</span><nav class=\"links\" aria-label=\"Site links\"><a href=\"https://handbook.example.com/\">Handbook</a>"), "{path}: {}", page.body);
        assert!(
            page.body
                .contains("<details class=\"links-menu\"><summary>Links</summary>")
        );
        assert_eq!(logos(&page.body).len(), 2, "{path}");
        assert!(stylesheet(&page.body).starts_with("/flare/style.css?brand="));
    }
    let reading = api
        .hosted
        .get(&format!("/s/{id}"))
        .cookie(&bob)
        .send()
        .await;
    assert!(
        reading
            .body
            .contains("<title>Release notes for 0.9 - Acme Research</title>")
    );
    assert!(
        reading
            .body
            .contains("<span class=\"note\">Shared with Flare</span>")
    );
    let missing = api.hosted.get("/s/0000").cookie(&bob).send().await;
    assert_eq!(missing.status, 404);
    assert!(
        missing.body.contains(" - Acme Research</title>"),
        "{}",
        missing.body
    );
    assert!(
        missing.body.contains("</svg>Acme Research</span></a>"),
        "{}",
        missing.body
    );
}

#[tokio::test]
async fn the_branded_stylesheet_holds_the_accent_rules_and_the_plain_one_does_not() {
    let api = Api::start_with(|app| app.with_brand(acme())).await;
    let bob = api.session("bob").await;
    let page = api.hosted.get("/inbox").cookie(&bob).send().await;
    let css = api.hosted.get(&stylesheet(&page.body)).send().await;
    assert_eq!(css.status, 200);
    assert!(
        css.body.contains("/* The deployment's accent */"),
        "{}",
        css.body
    );
    assert!(
        css.body
            .contains(":root[data-theme=\"dark\"] { --accent: oklch(72% ")
    );
    assert!(css.body.contains("/* The deployment's dark logo */"));
    let plain = Api::start().await;
    let css = plain.hosted.get("/flare/style.css").send().await;
    assert!(!css.body.contains("/* The deployment's accent */"));
    assert!(css.body.contains(":root[data-theme=\"dark\"]"));
}

#[tokio::test]
async fn a_logo_is_served_for_a_year_and_an_svg_logo_runs_nothing_and_is_sandboxed() {
    let api = Api::start_with(|app| app.with_brand(acme())).await;
    let bob = api.session("bob").await;
    let page = api.hosted.get("/inbox").cookie(&bob).send().await;
    let srcs = logos(&page.body);
    let png = api.hosted.get(&srcs[0]).send().await;
    assert_eq!(png.status, 200);
    assert_eq!(png.header("content-type"), Some("image/png"));
    assert_eq!(
        png.header("cache-control"),
        Some("public, max-age=31536000, immutable")
    );
    assert_eq!(png.header("x-content-type-options"), Some("nosniff"));
    let svg = api.hosted.get(&srcs[1]).send().await;
    assert_eq!(svg.status, 200);
    assert_eq!(svg.header("content-type"), Some("image/svg+xml"));
    assert_eq!(
        svg.header("content-security-policy"),
        Some("default-src 'none'; style-src 'unsafe-inline'; sandbox")
    );
    assert_eq!(svg.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(svg.body.as_bytes(), SVG);
    let unknown = api
        .hosted
        .get("/flare/assets/brand-logo-0000000000000000.svg")
        .send()
        .await;
    assert_eq!(unknown.status, 404);
}

#[tokio::test]
async fn each_choice_sets_or_clears_the_cookie_and_returns_to_the_page() {
    let api = Api::start().await;
    for (value, cookie) in [
        (
            "light",
            "__Host-flare_appearance=light; Path=/; Max-Age=31536000; SameSite=Lax; HttpOnly; Secure",
        ),
        (
            "dark",
            "__Host-flare_appearance=dark; Path=/; Max-Age=31536000; SameSite=Lax; HttpOnly; Secure",
        ),
        (
            "system",
            "__Host-flare_appearance=; Path=/; Max-Age=0; SameSite=Lax; HttpOnly; Secure",
        ),
    ] {
        let reply = choose(&api, &[("appearance", value), ("back", "/s/abc?v=2")]).await;
        assert_eq!(reply.status, 303, "{value}: {}", reply.body);
        assert_eq!(reply.header("location"), Some("/s/abc?v=2"));
        assert_eq!(reply.header("set-cookie"), Some(cookie));
    }
}

#[tokio::test]
async fn an_off_site_return_path_returns_to_the_root() {
    let api = Api::start().await;
    for back in ["https://evil.example/", "//evil.example", "/\\evil.example"] {
        let reply = choose(&api, &[("appearance", "dark"), ("back", back)]).await;
        assert_eq!(reply.status, 303, "{back}");
        assert_eq!(reply.header("location"), Some("/"), "{back}");
    }
}

#[tokio::test]
async fn the_brand_mark_leads_to_the_root_on_the_hosted_site_and_to_the_index_on_the_local_site() {
    let api = Api::start().await;
    let hosted = api.hosted.get("/no-such-place").send().await;
    assert!(hosted.status >= 400, "{}", hosted.status);
    assert!(
        hosted.body.contains("<a class=\"mark-link\" href=\"/\">"),
        "the hosted refusal page's mark does not lead to /"
    );
    let local = Server::start().await;
    let cookie = local.sign_in().await;
    let page = local.get("/no-such-place").cookie(&cookie).send().await;
    assert!(page.status >= 400, "{}", page.status);
    assert!(
        page.body
            .contains("<a class=\"mark-link\" href=\"/flare/\">"),
        "the local refusal page's mark does not lead to /flare/"
    );
}

#[tokio::test]
async fn a_value_other_than_system_light_or_dark_is_refused_and_sets_no_cookie() {
    let api = Api::start().await;
    for pairs in [
        &[("appearance", "blue")][..],
        &[("back", "/inbox")][..],
        &[("appearance", "dark"), ("appearance", "light")][..],
    ] {
        let reply = choose(&api, pairs).await;
        assert_eq!(reply.status, 400, "{pairs:?}");
        assert!(reply.body.contains("request::bad_query"), "{}", reply.body);
        assert_eq!(reply.header("set-cookie"), None);
    }
    let admitted = choose(&api, &[("appearance", "dark")]).await;
    assert_eq!(admitted.status, 303);
}

#[tokio::test]
async fn a_choice_posted_from_another_origin_is_refused_and_sets_no_cookie() {
    let api = Api::start().await;
    let reply = api
        .hosted
        .request("POST", "/flare/appearance")
        .header("Origin", "https://evil.example")
        .header("Sec-Fetch-Site", "cross-site")
        .form(&[(String::from("appearance"), String::from("dark"))])
        .send()
        .await;
    assert_eq!(reply.status, 403, "{}", reply.body);
    assert!(reply.body.contains("request::origin"));
    assert_eq!(reply.header("set-cookie"), None);
    let admitted = choose(&api, &[("appearance", "dark")]).await;
    assert_eq!(admitted.status, 303);
}

#[tokio::test]
async fn the_cookie_marks_every_page_with_the_chosen_theme_and_another_value_leaves_it_unmarked() {
    let api = Api::start().await;
    let token = api.token_for("alice").await;
    let id = api
        .share(&token, "Release notes", &["bob@example.com"], &[])
        .await;
    let bob = api.session("bob").await;
    for (cookie, root, pressed) in [
        (
            "__Host-flare_appearance=dark",
            "<html lang=\"en\" data-theme=\"dark\">",
            "dark",
        ),
        (
            "__Host-flare_appearance=light",
            "<html lang=\"en\" data-theme=\"light\">",
            "light",
        ),
        (
            "__Host-flare_appearance=blue",
            "<html lang=\"en\">",
            "system",
        ),
    ] {
        let both = format!("{bob}; {cookie}");
        for path in [
            format!("/s/{id}"),
            String::from("/inbox"),
            String::from("/mine"),
        ] {
            let page = api.hosted.get(&path).cookie(&both).send().await;
            assert_eq!(page.status, 200, "{path}: {}", page.body);
            assert!(page.body.contains(root), "{cookie} {path}");
            assert!(
                page.body
                    .contains(&format!("value=\"{pressed}\" aria-pressed=\"true\"")),
                "{cookie} {path}"
            );
        }
        let problem = api.hosted.get("/s/0000").cookie(&both).send().await;
        assert!(problem.body.contains(root), "{cookie}: {}", problem.body);
    }
}

#[tokio::test]
async fn a_board_pages_frame_takes_the_readers_theme_on_the_local_site() {
    let server = Server::start().await;
    server.seed_page().await;
    let cookie = server.sign_in().await;
    for (theme, root) in [
        (
            "__Host-flare_appearance=dark",
            "<html lang=\"en\" data-theme=\"dark\">",
        ),
        (
            "__Host-flare_appearance=light",
            "<html lang=\"en\" data-theme=\"light\">",
        ),
        ("other=1", "<html lang=\"en\">"),
    ] {
        let reply = server
            .get(&format!("/pages/{PAGE}"))
            .cookie(&format!("{cookie}; {theme}"))
            .send()
            .await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        assert!(
            reply.body.starts_with(&format!("<!DOCTYPE html>\n{root}")),
            "{theme}"
        );
        let (_, rest) = reply.body.split_once("srcdoc=\"").unwrap();
        let srcdoc = unescape(rest.split_once('"').unwrap().0);
        assert!(srcdoc.contains(root), "{theme}: {srcdoc}");
    }
}

/// A logo three times as wide as it is high, as the mockup's wordmark is,
/// so the header's phone layout is tested with a wide brand.
const WIDE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 72 24"><rect width="72" height="24" rx="5" fill="#2b7a63"/></svg>"##;
const DARK_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 72 24"><rect width="72" height="24" rx="5" fill="#a8e0cc"/></svg>"##;

/// The branding journey of `ui/flare/tests/acceptance/brand.spec.ts`, run
/// in Chromium and WebKit against an Acme-branded server and its memory
/// stores, in the journey's light, dark and phone projects. The browser
/// reaches the server through a TLS front, so it keeps the Secure cookies
/// the server sets. The deployment turns access requests on. alice shares
/// a flare with bob and publishes a second version of it, so bob has a
/// compare page; carol, who has no access, gets the no-access page. bob's
/// and carol's session cookies stand for their sign-ins in the browser.
/// `FLARE_BRAND_JOURNEY` names the `ui/flare` directory; with it unset the
/// test only checks that the reading, compare and no-access pages carry
/// the brand.
#[tokio::test(flavor = "multi_thread")]
async fn a_reader_sees_the_brand_and_picks_dark_light_and_system_appearance_in_a_browser() {
    let brand = acme()
        .with_logo(Logo::try_from(WIDE_SVG.to_vec()).unwrap())
        .with_logo_dark(Logo::try_from(DARK_SVG.to_vec()).unwrap());
    let api = Api::start_asking_owner_behind_tls_with(|app| app.with_brand(brand)).await;
    let token = api.token_for("alice").await;
    let id = api
        .share(&token, "Release notes for 0.9", &["bob@example.com"], &[])
        .await;
    api.publish(
        "alice",
        &id,
        "# Release notes for 0.9\n\nThis release moves search to the new index.\n",
    )
    .await;
    let bob = api.session("bob").await;
    let carol = api.session("carol").await;
    for (path, cookie, status) in [
        (format!("/s/{id}"), &bob, 200),
        (format!("/s/{id}/compare?from=1&to=2"), &bob, 200),
        (format!("/s/{id}"), &carol, 403),
    ] {
        let page = api.hosted.get(&path).cookie(cookie).send().await;
        assert_eq!(page.status, status, "{path}: {}", page.body);
        assert!(page.body.contains("Acme Research</span>"), "{}", page.body);
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "CI names the ui/flare directory for the journey this test starts"
    )]
    let Some(ui) = std::env::var_os("FLARE_BRAND_JOURNEY") else {
        return;
    };
    let origin = api.hosted.origin.clone();
    let status = tokio::task::block_in_place(|| {
        #[expect(
            clippy::disallowed_methods,
            reason = "the test runs Playwright, which drives a browser against this server, and waits for it to exit"
        )]
        std::process::Command::new("pnpm")
            .args(["exec", "playwright", "test", "tests/acceptance/brand.spec.ts"])
            .current_dir(ui)
            .env("FLARE_JOURNEY_ORIGIN", &origin)
            .env("FLARE_JOURNEY_COOKIE", &bob)
            .env("FLARE_JOURNEY_STRANGER_COOKIE", &carol)
            .env("FLARE_JOURNEY_FLARE", &id)
            .status()
    })
    .unwrap();
    assert!(status.success(), "the branding journey failed: {status}");
}
