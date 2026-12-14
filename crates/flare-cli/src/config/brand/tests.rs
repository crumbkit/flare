//! Unit tests of `hosted.brand`: each limit and refusal names its key, and
//! each refused value has an accepted twin.

use super::super::tests::{HOSTED, hosted_with};
use super::super::{Problem, Site, parse};
use flare_server::{Accent, Brand, BrandLink, BrandName, Logo};

/// The absolute path of the brand fixture `name`.
fn fixture(name: &str) -> String {
    format!("{}/tests/fixtures/brand/{name}", env!("CARGO_MANIFEST_DIR"))
}

/// The hosted config with `brand` as its brand section.
fn branded(brand: &str) -> String {
    hosted_with(&format!("\"brand\":{brand}"))
}

/// The brand the config gives, or its refusal's message.
fn brand(text: &str) -> Result<Brand, String> {
    match parse(text) {
        Ok(config) => match config.site {
            Site::Hosted(hosted) => Ok(hosted.brand),
            Site::Local { .. } => panic!("{text} is not a hosted config"),
        },
        Err(Problem::Invalid(message)) => Err(message),
    }
}

/// The refusal's message, which must name `key`.
fn refused_naming(text: &str, key: &str) {
    let message = brand(text).expect_err(text);
    assert!(message.contains(key), "{key}: {message}");
}

#[test]
fn a_hosted_section_without_a_brand_gives_flares_own_brand() {
    assert_eq!(brand(HOSTED).unwrap(), Brand::default());
    assert_eq!(brand(&branded("{}")).unwrap(), Brand::default());
}

#[test]
fn a_full_brand_is_read_with_its_logos_from_disk() {
    let text = branded(&format!(
        r##"{{"name":"Acme Research","logo":"{}","logo_dark":"{}","accent":"#2b7a63","links":[{{"label":"Handbook","href":"https://handbook.example.com/"}},{{"label":"Status","href":"https://status.example.com/","new_tab":true}}]}}"##,
        fixture("acme.png"),
        fixture("acme-dark.svg"),
    ));
    let read = |name: &str| Logo::try_from(std::fs::read(fixture(name)).unwrap()).unwrap();
    let expected = Brand::default()
        .with_name(BrandName::try_from("Acme Research").unwrap())
        .with_logo(read("acme.png"))
        .with_logo_dark(read("acme-dark.svg"))
        .with_accent(Accent::try_from("#2b7a63").unwrap())
        .with_links(vec![
            BrandLink::new("Handbook", "https://handbook.example.com/", false).unwrap(),
            BrandLink::new("Status", "https://status.example.com/", true).unwrap(),
        ])
        .unwrap();
    assert_eq!(brand(&text).unwrap(), expected);
}

#[test]
fn an_unknown_key_in_the_brand_or_a_link_is_refused_naming_it() {
    refused_naming(&branded(r##"{"colour":"#2b7a63"}"##), "hosted.brand");
    refused_naming(&branded(r##"{"colour":"#2b7a63"}"##), "colour");
    refused_naming(
        &branded(r##"{"links":[{"label":"Help","href":"https://example.com/","target":"x"}]}"##),
        "hosted.brand.links[0]",
    );
    assert!(brand(&branded(r##"{"accent":"#2b7a63"}"##)).is_ok());
}

#[test]
fn a_bad_name_is_refused_naming_hosted_brand_name() {
    for name in [
        "\"\"",
        &format!("\"{}\"", "a".repeat(41)),
        "\"Acme\\nResearch\"",
        "7",
    ] {
        refused_naming(
            &branded(&format!("{{\"name\":{name}}}")),
            "hosted.brand.name",
        );
    }
    assert!(brand(&branded(&format!("{{\"name\":\"{}\"}}", "a".repeat(40)))).is_ok());
}

#[test]
fn a_bad_accent_is_refused_naming_hosted_brand_accent() {
    for accent in ["\"2b7a63\"", "\"#2b7a6\"", "\"red\"", "\"#2b7a6g\""] {
        refused_naming(
            &branded(&format!("{{\"accent\":{accent}}}")),
            "hosted.brand.accent",
        );
    }
}

#[test]
fn a_bad_link_is_refused_naming_its_index_and_field() {
    let good = r##"{"label":"Help","href":"https://help.example.com/"}"##;
    for (bad, key) in [
        (
            r##"{"label":"","href":"https://help.example.com/"}"##,
            "hosted.brand.links[2].label",
        ),
        (
            r##"{"label":"A label that is far too long","href":"https://help.example.com/"}"##,
            "hosted.brand.links[2].label",
        ),
        (
            r##"{"label":"Help","href":"http://help.example.com/"}"##,
            "hosted.brand.links[2].href",
        ),
        (
            r##"{"label":"Help","href":"javascript:alert(1)"}"##,
            "hosted.brand.links[2].href",
        ),
        (
            r##"{"label":"Help","href":"https://user:pw@help.example.com/"}"##,
            "hosted.brand.links[2].href",
        ),
        (
            r##"{"href":"https://help.example.com/"}"##,
            "hosted.brand.links[2]",
        ),
    ] {
        refused_naming(
            &branded(&format!("{{\"links\":[{good},{good},{bad}]}}")),
            key,
        );
    }
    assert!(brand(&branded(&format!("{{\"links\":[{good},{good},{good}]}}"))).is_ok());
}

#[test]
fn a_seventh_link_is_refused_naming_hosted_brand_links() {
    let link = r##"{"label":"Help","href":"https://help.example.com/"}"##;
    let six = vec![link; 6].join(",");
    assert!(brand(&branded(&format!("{{\"links\":[{six}]}}"))).is_ok());
    refused_naming(
        &branded(&format!("{{\"links\":[{six},{link}]}}")),
        "hosted.brand.links",
    );
}

#[test]
fn a_missing_relative_oversized_or_wrongly_typed_logo_is_refused_naming_its_key() {
    for key in ["logo", "logo_dark"] {
        let with = |path: &str| {
            let light = if key == "logo" {
                path.to_owned()
            } else {
                fixture("acme.svg")
            };
            let dark = if key == "logo_dark" {
                format!(",\"logo_dark\":\"{path}\"")
            } else {
                String::new()
            };
            branded(&format!("{{\"logo\":\"{light}\"{dark}}}"))
        };
        let qualified = format!("hosted.brand.{key}");
        for path in [
            fixture("missing.svg"),
            String::from("logo.svg"),
            String::from("/dev/zero"),
            fixture("not-a-logo.gif"),
        ] {
            refused_naming(&with(&path), &qualified);
        }
        assert!(brand(&with(&fixture("acme.svg"))).is_ok(), "{key}");
    }
}

#[test]
fn a_dark_logo_without_a_logo_is_refused_naming_both_keys() {
    let text = branded(&format!("{{\"logo_dark\":\"{}\"}}", fixture("acme.svg")));
    refused_naming(&text, "hosted.brand.logo_dark");
    refused_naming(&text, "hosted.brand.logo");
}

#[test]
fn no_refusal_repeats_the_refused_value() {
    let message = brand(&branded(r##"{"accent":"secret-looking-value"}"##)).unwrap_err();
    assert!(!message.contains("secret-looking-value"), "{message}");
}
