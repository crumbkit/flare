//! Unit tests of the brand's limits, the accent's derived tokens, the logo
//! files and the stylesheet's brand rules.

use super::colour::{Oklch, contrast, tokens};
use super::{Accent, Brand, BrandLink, BrandName, Branding, LinkRefusal, Logo, LogoRefusal};

#[test]
fn a_name_of_one_to_forty_characters_without_control_characters_is_accepted() {
    for name in ["A", "Acme Research", &"é".repeat(40)] {
        assert_eq!(BrandName::try_from(name).unwrap().as_str(), name);
    }
}

#[test]
fn an_empty_name_a_name_over_forty_characters_or_one_with_a_control_character_is_refused() {
    for name in ["", &"a".repeat(41), "Acme\nResearch", "Acme\u{7f}"] {
        assert!(BrandName::try_from(name).is_err(), "{name:?}");
    }
}

#[test]
fn a_six_digit_hex_colour_is_an_accent_in_either_case() {
    for text in ["#2b7a63", "#2B7A63", "#000000", "#ffffff"] {
        assert!(Accent::try_from(text).is_ok(), "{text}");
    }
}

#[test]
fn an_accent_that_is_not_six_hex_digits_after_a_hash_is_refused() {
    for text in [
        "2b7a63", "#2b7a6", "#2b7a633", "#2b7a6g", "#fff", "", "red", "#2b7a63 ",
    ] {
        assert!(Accent::try_from(text).is_err(), "{text:?}");
    }
}

#[test]
fn a_link_with_a_label_of_one_to_24_characters_and_an_https_address_is_accepted() {
    let link = BrandLink::new("Handbook", "https://handbook.example.com/start", false).unwrap();
    assert_eq!(link.label(), "Handbook");
    assert_eq!(link.href(), "https://handbook.example.com/start");
    assert!(!link.new_tab());
    let status = BrandLink::new(&"s".repeat(24), "https://status.example.com", true).unwrap();
    assert_eq!(status.href(), "https://status.example.com/");
    assert!(status.new_tab());
}

#[test]
fn a_link_label_that_is_empty_too_long_or_holds_a_control_character_is_refused() {
    for label in ["", &"s".repeat(25), "Help\tdesk"] {
        assert!(
            matches!(
                BrandLink::new(label, "https://example.com", false),
                Err(LinkRefusal::Label)
            ),
            "{label:?}"
        );
    }
}

#[test]
fn a_link_address_that_is_not_https_with_a_host_and_no_credentials_is_refused() {
    for href in [
        "http://example.com",
        "javascript:alert(1)",
        "data:text/html,hi",
        "https://",
        "https://user@example.com/",
        "https://user:pass@example.com/",
        "/relative",
        "",
        "HTTPS://example.com\n",
    ] {
        assert!(
            matches!(BrandLink::new("Help", href, false), Err(LinkRefusal::Href)),
            "{href:?}"
        );
    }
}

#[test]
fn a_brand_takes_up_to_six_links_and_refuses_a_seventh() {
    let link = || BrandLink::new("Help", "https://example.com", false).unwrap();
    assert!(Brand::default().with_links(vec![link(); 6]).is_ok());
    assert!(Brand::default().with_links(vec![link(); 7]).is_err());
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
const WEBP: &[u8] = b"RIFF\x10\0\0\0WEBPVP8 ";
const SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect width="24" height="24"/></svg>"#;

#[test]
fn a_png_webp_or_svg_logo_is_typed_from_its_first_bytes() {
    let xml = [b"<?xml version=\"1.0\"?>\n".as_slice(), SVG].concat();
    for (bytes, extension) in [
        (PNG.to_vec(), "png"),
        (WEBP.to_vec(), "webp"),
        (SVG.to_vec(), "svg"),
        (xml, "svg"),
    ] {
        let logo = Logo::try_from(bytes).unwrap();
        assert_eq!(logo.extension(), extension);
    }
}

#[test]
fn a_logo_of_another_type_or_over_64_kib_is_refused() {
    for bytes in [
        b"GIF89a".to_vec(),
        b"<html><body>hi</body></html>".to_vec(),
        Vec::new(),
        vec![0xff; 10],
    ] {
        assert!(
            matches!(Logo::try_from(bytes.clone()), Err(LogoRefusal::Type)),
            "{bytes:?}"
        );
    }
    let mut big = PNG.to_vec();
    big.resize(64 * 1024, 0);
    assert!(Logo::try_from(big.clone()).is_ok());
    big.push(0);
    assert!(matches!(Logo::try_from(big), Err(LogoRefusal::Size)));
}

#[test]
fn white_and_black_convert_to_the_ends_of_oklab_lightness() {
    let white = Oklch::from_hex(0xff, 0xff, 0xff);
    let black = Oklch::from_hex(0, 0, 0);
    assert!((white.l - 1.0).abs() < 1e-3, "{white:?}");
    assert!(white.c < 1e-3, "{white:?}");
    assert!(black.l.abs() < 1e-3, "{black:?}");
}

#[test]
fn flares_own_accent_converts_back_to_its_hue() {
    // oklch(46% .15 230) is about #0060a0; its hue is near 230.
    let accent = Oklch::from_hex(0x00, 0x60, 0xa0);
    assert!((accent.h - 245.0).abs() < 20.0, "{accent:?}");
    assert!((accent.l - 0.46).abs() < 0.03, "{accent:?}");
}

/// The tokens flare's own stylesheet sets, for contrast checks against
/// the derived ones.
const LIGHT_CARD: Oklch = Oklch {
    l: 0.995,
    c: 0.002,
    h: 240.0,
};
const LIGHT_APP: Oklch = Oklch {
    l: 0.97,
    c: 0.005,
    h: 240.0,
};
const DARK_CARD: Oklch = Oklch {
    l: 0.22,
    c: 0.012,
    h: 240.0,
};
const DARK_APP: Oklch = Oklch {
    l: 0.17,
    c: 0.012,
    h: 240.0,
};
const LIGHT_ON_ACCENT: Oklch = Oklch {
    l: 0.995,
    c: 0.002,
    h: 240.0,
};
const DARK_ON_ACCENT: Oklch = Oklch {
    l: 0.17,
    c: 0.012,
    h: 240.0,
};

/// A sample of brand colours across the hue circle, saturated and greyed,
/// light and dark.
fn sample() -> Vec<(u8, u8, u8)> {
    let mut colours = vec![(0, 0, 0), (0xff, 0xff, 0xff), (0x80, 0x80, 0x80)];
    for step in 0..24_u16 {
        let hue = f64::from(step) * 15.0;
        for (l, c) in [(0.5, 0.2), (0.85, 0.15), (0.3, 0.1), (0.6, 0.05)] {
            colours.push(Oklch { l, c, h: hue }.to_srgb_bytes());
        }
    }
    colours.extend([
        (0xff, 0, 0),
        (0, 0xff, 0),
        (0, 0, 0xff),
        (0xff, 0xff, 0),
        (0x2b, 0x7a, 0x63),
    ]);
    colours
}

#[test]
fn every_sampled_accent_keeps_its_links_and_buttons_at_4_5_to_1_in_both_themes() {
    for (r, g, b) in sample() {
        let tokens = tokens(Oklch::from_hex(r, g, b));
        let checks = [
            ("light accent on card", tokens.light.accent, LIGHT_CARD),
            ("light accent on app", tokens.light.accent, LIGHT_APP),
            (
                "light on-accent on accent",
                LIGHT_ON_ACCENT,
                tokens.light.accent,
            ),
            ("light ink on tint", tokens.light.ink, tokens.light.tint),
            ("dark accent on card", tokens.dark.accent, DARK_CARD),
            ("dark accent on app", tokens.dark.accent, DARK_APP),
            (
                "dark on-accent on accent",
                DARK_ON_ACCENT,
                tokens.dark.accent,
            ),
            ("dark ink on tint", tokens.dark.ink, tokens.dark.tint),
        ];
        for (what, fore, back) in checks {
            let ratio = contrast(fore, back);
            assert!(ratio >= 4.5, "#{r:02x}{g:02x}{b:02x} {what}: {ratio:.2}");
        }
    }
}

#[test]
fn every_derived_token_is_inside_srgb_and_keeps_the_accents_hue() {
    for (r, g, b) in sample() {
        let brand = Oklch::from_hex(r, g, b);
        let tokens = tokens(brand);
        for token in [
            tokens.light.accent,
            tokens.light.tint,
            tokens.light.ink,
            tokens.dark.accent,
            tokens.dark.tint,
            tokens.dark.ink,
        ] {
            assert!(token.in_srgb(), "#{r:02x}{g:02x}{b:02x}: {token:?}");
            assert!(token.c <= brand.c + 1e-9, "{token:?} {brand:?}");
            if token.c > 0.0 {
                assert!(
                    (token.h - brand.h.round()).abs() < 0.051,
                    "{token:?} {brand:?}"
                );
            }
        }
    }
}

#[test]
fn the_accent_takes_flares_lightness_levels_in_each_theme() {
    let tokens = tokens(Oklch::from_hex(0x2b, 0x7a, 0x63));
    let levels = [
        tokens.light.accent.l,
        tokens.light.tint.l,
        tokens.light.ink.l,
        tokens.dark.accent.l,
        tokens.dark.tint.l,
        tokens.dark.ink.l,
    ];
    assert_eq!(levels, [0.46, 0.92, 0.30, 0.72, 0.32, 0.86]);
}

#[test]
fn a_token_is_written_as_oklch_with_a_percentage_lightness() {
    let token = Oklch {
        l: 0.46,
        c: 0.0912,
        h: 170.04,
    };
    assert_eq!(token.css(), "oklch(46% 0.091 170)");
}

#[test]
fn a_brand_without_an_accent_or_dark_logo_adds_no_rule_and_keeps_the_stylesheets_address() {
    let plain = Branding::default();
    assert_eq!(plain.href(), "/flare/style.css");
    assert_eq!(plain.stylesheet(), crate::docs::stylesheet());
    assert_eq!(plain.name(), "flare");
    let named = Branding::new(Brand::default().with_name(BrandName::try_from("Acme").unwrap()));
    assert_eq!(named.href(), "/flare/style.css");
    assert_eq!(named.stylesheet(), crate::docs::stylesheet());
    assert_eq!(named.name(), "Acme");
}

#[test]
fn an_accent_appends_its_tokens_for_light_a_dark_system_and_a_chosen_dark() {
    let branding =
        Branding::new(Brand::default().with_accent(Accent::try_from("#2b7a63").unwrap()));
    let css = branding.stylesheet();
    let base = crate::docs::stylesheet();
    let rules = css.strip_prefix(base.as_str()).unwrap();
    assert!(rules.contains(":root { --accent: oklch(46% "), "{rules}");
    assert!(rules.contains("@media (prefers-color-scheme: dark) { :root:not([data-theme=\"light\"]) { --accent: oklch(72% "), "{rules}");
    assert!(
        rules.contains(":root[data-theme=\"dark\"] { --accent: oklch(72% "),
        "{rules}"
    );
    assert!(rules.contains("--unread: var(--accent);"), "{rules}");
    assert!(!rules.contains('<'));
}

#[test]
fn the_stylesheets_address_changes_with_the_brand_rules() {
    let one = Branding::new(Brand::default().with_accent(Accent::try_from("#2b7a63").unwrap()));
    let two = Branding::new(Brand::default().with_accent(Accent::try_from("#7a2b63").unwrap()));
    let again = Branding::new(Brand::default().with_accent(Accent::try_from("#2b7a63").unwrap()));
    assert!(
        one.href().starts_with("/flare/style.css?brand="),
        "{}",
        one.href()
    );
    assert_ne!(one.href(), two.href());
    assert_eq!(one.href(), again.href());
}

#[test]
fn a_logo_is_served_under_a_name_that_holds_its_hash_and_type() {
    let branding = Branding::new(Brand::default().with_logo(Logo::try_from(SVG.to_vec()).unwrap()));
    let (name, logo) = branding.logos().next().unwrap();
    assert!(
        name.starts_with("brand-logo-") && name.ends_with(".svg"),
        "{name}"
    );
    assert_eq!(logo.bytes().as_ref(), SVG);
    assert!(branding.logo(name).is_some());
    assert!(branding.logo("brand-logo-00000000.svg").is_none());
}

#[test]
fn a_dark_logo_adds_the_rules_that_swap_the_two_in_the_dark_theme() {
    let light = Logo::try_from(PNG.to_vec()).unwrap();
    let dark = Logo::try_from(SVG.to_vec()).unwrap();
    let both = Branding::new(
        Brand::default()
            .with_logo(light.clone())
            .with_logo_dark(dark),
    );
    assert_eq!(both.logos().count(), 2);
    let css = both.stylesheet();
    assert!(
        css.contains(".brand .logo-dark { display: none; }"),
        "{css}"
    );
    assert!(css.contains(":root[data-theme=\"dark\"] .brand .logo-light { display: none; }"));
    let one = Branding::new(Brand::default().with_logo(light));
    assert_eq!(one.href(), "/flare/style.css");
}
