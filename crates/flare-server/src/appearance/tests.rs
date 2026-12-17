//! Unit tests of the reader's appearance: the cookie, the page's mark, the
//! form's fields and the return path.

use super::{Choice, Theme, back, choice, set_cookie};
use crate::site::SiteKind;
use http::HeaderMap;
use http::header::COOKIE;

fn with_cookie(values: &[&str]) -> HeaderMap {
    let mut headers = HeaderMap::new();
    for value in values {
        headers.append(COOKIE, value.parse().unwrap());
    }
    headers
}

#[test]
fn the_cookie_light_or_dark_chooses_that_theme() {
    assert_eq!(
        Theme::of(&with_cookie(&["__Host-flare_appearance=light"])),
        Theme::Light
    );
    assert_eq!(
        Theme::of(&with_cookie(&["a=b; __Host-flare_appearance=dark"])),
        Theme::Dark
    );
}

#[test]
fn no_cookie_another_value_or_two_cookies_follow_the_system() {
    for values in [
        &[][..],
        &["__Host-flare_appearance=blue"][..],
        &["__Host-flare_appearance=Dark"][..],
        &["__Host-flare_appearance="][..],
        &["__Host-flare_appearance=dark; __Host-flare_appearance=light"][..],
        &["other=dark"][..],
    ] {
        assert_eq!(Theme::of(&with_cookie(values)), Theme::System, "{values:?}");
    }
}

#[test]
fn a_chosen_theme_marks_the_pages_root_and_the_system_leaves_it_unmarked() {
    assert_eq!(Theme::System.html(), "<html lang=\"en\">");
    assert_eq!(
        Theme::Light.html(),
        "<html lang=\"en\" data-theme=\"light\">"
    );
    assert_eq!(Theme::Dark.html(), "<html lang=\"en\" data-theme=\"dark\">");
}

#[test]
fn light_and_dark_set_a_year_long_host_bound_secure_cookie() {
    assert_eq!(
        set_cookie(Choice::Dark),
        "__Host-flare_appearance=dark; Path=/; Max-Age=31536000; SameSite=Lax; HttpOnly; Secure"
    );
    assert_eq!(
        set_cookie(Choice::Light),
        "__Host-flare_appearance=light; Path=/; Max-Age=31536000; SameSite=Lax; HttpOnly; Secure"
    );
}

#[test]
fn system_clears_the_cookie() {
    assert_eq!(
        set_cookie(Choice::System),
        "__Host-flare_appearance=; Path=/; Max-Age=0; SameSite=Lax; HttpOnly; Secure"
    );
}

#[test]
fn each_of_the_three_values_and_a_return_path_are_read_from_the_form() {
    for (text, expected) in [
        ("system", Choice::System),
        ("light", Choice::Light),
        ("dark", Choice::Dark),
    ] {
        let body = format!("back=%2Fs%2Fabc%3Fv%3D2&appearance={text}");
        assert_eq!(
            choice(body.as_bytes(), SiteKind::Hosted),
            Ok((expected, String::from("/s/abc?v=2")))
        );
    }
    assert_eq!(
        choice(b"appearance=dark", SiteKind::Hosted),
        Ok((Choice::Dark, String::from("/")))
    );
    assert_eq!(
        choice(b"appearance=dark", SiteKind::Local),
        Ok((Choice::Dark, String::from("/flare/")))
    );
}

#[test]
fn a_form_with_another_value_none_or_two_is_refused() {
    for body in [
        "appearance=blue",
        "appearance=Dark",
        "",
        "back=%2F",
        "appearance=dark&appearance=light",
        "appearance=dark&back=%2Fa&back=%2Fb",
    ] {
        assert!(
            choice(body.as_bytes(), SiteKind::Hosted).is_err(),
            "{body:?}"
        );
    }
}

#[test]
fn a_local_path_is_kept_as_the_return_path() {
    for path in [
        "/",
        "/s/abc",
        "/mine?after=xyz",
        "/inbox#top",
        &format!("/{}", "a".repeat(2047)),
    ] {
        assert_eq!(back(path, SiteKind::Hosted), path);
    }
}

#[test]
fn an_off_site_relative_controlled_or_long_return_path_returns_to_the_sites_home() {
    for path in [
        "",
        "s/abc",
        "//evil.example",
        "/\\evil.example",
        "https://evil.example/",
        "javascript:alert(1)",
        "/a\nb",
        "/a\tb",
        &format!("/{}", "a".repeat(2048)),
    ] {
        assert_eq!(back(path, SiteKind::Hosted), "/", "{path:?}");
        assert_eq!(back(path, SiteKind::Local), "/flare/", "{path:?}");
    }
}
