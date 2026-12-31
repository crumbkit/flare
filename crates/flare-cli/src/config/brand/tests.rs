//! Unit tests of `hosted.brand`: each limit and refusal names its key, and
//! each refused value has an accepted twin.

use super::super::tests::{HOSTED, hosted_with};
use super::super::{Problem, parse};
use super::{BrandRefusal, LogoKey};
use flare_server::{Accent, Brand, BrandLink, BrandName, LinkRefusal, Logo, LogoRefusal};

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
            Some(hosted) => Ok(*hosted.brand),
            None => panic!("{text} is not a hosted config"),
        },
        Err(problem) => Err(problem.to_string()),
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
    let six = [link; 6].join(",");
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

/// The refusal of `text`, which must be refused.
fn problem(text: &str) -> Problem {
    match parse(text) {
        Err(problem) => problem,
        Ok(_) => panic!("{text} was accepted"),
    }
}

#[test]
fn a_brand_or_a_link_given_as_a_list_is_refused_as_not_an_object() {
    for brand in [
        r#"["Acme"]"#,
        r##"["Acme Research",null,null,"#2b7a63",[]]"##,
    ] {
        let refused = problem(&branded(brand));
        assert!(matches!(refused, Problem::Shape(_)), "{brand}: {refused}");
        assert_eq!(
            refused.to_string(),
            "hosted.brand must be an object",
            "{brand}"
        );
    }
    let refused = problem(&branded(
        r#"{"links":[["Help","https://help.example.com/"]]}"#,
    ));
    assert!(matches!(refused, Problem::Shape(_)), "{refused}");
    assert_eq!(
        refused.to_string(),
        "hosted.brand.links[0] must be an object"
    );
}

#[test]
fn a_null_at_an_optional_brand_key_counts_as_absent() {
    assert_eq!(brand(&branded("null")).unwrap(), Brand::default());
    assert_eq!(
        brand(&branded(
            r#"{"name":null,"logo":null,"logo_dark":null,"accent":null,"links":null}"#
        ))
        .unwrap(),
        Brand::default()
    );
    let expected = Brand::default()
        .with_links(vec![
            BrandLink::new("Help", "https://help.example.com/", false).unwrap(),
        ])
        .unwrap();
    assert_eq!(
        brand(&branded(
            r#"{"links":[{"label":"Help","href":"https://help.example.com/","new_tab":null}]}"#
        ))
        .unwrap(),
        expected
    );
}

#[test]
fn a_null_label_or_href_is_refused_naming_it() {
    for (link, message) in [
        (
            r#"{"label":null,"href":"https://help.example.com/"}"#,
            "hosted.brand.links[0].label must be text",
        ),
        (
            r#"{"label":"Help","href":null}"#,
            "hosted.brand.links[0].href must be text",
        ),
    ] {
        let refused = problem(&branded(&format!("{{\"links\":[{link}]}}")));
        assert!(matches!(refused, Problem::Shape(_)), "{link}: {refused}");
        assert_eq!(refused.to_string(), message, "{link}");
    }
}

#[test]
fn an_unknown_key_a_missing_label_and_a_key_that_is_not_text_take_the_shared_wording() {
    for (brand, message) in [
        (
            r##"{"colour":"#2b7a63"}"##,
            "hosted.brand.colour: unknown field `colour`, expected one of `name`, `logo`, `logo_dark`, `accent`, `links`",
        ),
        (
            r#"{"links":[{"href":"https://help.example.com/"}]}"#,
            "hosted.brand.links[0]: missing field `label`",
        ),
        (r#"{"name":7}"#, "hosted.brand.name must be text"),
        (r#"{"logo":7}"#, "hosted.brand.logo must be text"),
        (
            r#"{"logo_dark":true}"#,
            "hosted.brand.logo_dark must be text",
        ),
        (r#"{"accent":[]}"#, "hosted.brand.accent must be text"),
    ] {
        let refused = problem(&branded(brand));
        assert!(matches!(refused, Problem::Shape(_)), "{brand}: {refused}");
        assert_eq!(refused.to_string(), message, "{brand}");
    }
}

/// Whether a brand refusal is the expected one.
type Expected = fn(&BrandRefusal) -> bool;

#[test]
fn each_brand_value_refusal_is_its_own_variant() {
    let link = r#"{"label":"Help","href":"https://help.example.com/"}"#;
    let seven = [link; 7].join(",");
    let cases: [(String, Expected); 7] = [
        (r#"{"name":""}"#.to_owned(), |refusal| {
            matches!(refusal, BrandRefusal::Name(_))
        }),
        (r#"{"accent":"red"}"#.to_owned(), |refusal| {
            matches!(refusal, BrandRefusal::Accent(_))
        }),
        (r#"{"logo":"logo.svg"}"#.to_owned(), |refusal| {
            matches!(refusal, BrandRefusal::LogoNotAbsolute(LogoKey::Light))
        }),
        (
            format!("{{\"logo\":\"{}\"}}", fixture("missing.svg")),
            |refusal| {
                matches!(
                    refusal,
                    BrandRefusal::LogoUnreadable {
                        key: LogoKey::Light,
                        ..
                    }
                )
            },
        ),
        (
            format!(
                "{{\"logo\":\"{}\",\"logo_dark\":\"{}\"}}",
                fixture("acme.svg"),
                fixture("not-a-logo.gif")
            ),
            |refusal| {
                matches!(
                    refusal,
                    BrandRefusal::Logo {
                        key: LogoKey::Dark,
                        refusal: LogoRefusal::Type
                    }
                )
            },
        ),
        (
            format!("{{\"logo_dark\":\"{}\"}}", fixture("acme.svg")),
            |refusal| matches!(refusal, BrandRefusal::DarkWithoutLight),
        ),
        (format!("{{\"links\":[{seven}]}}"), |refusal| {
            matches!(refusal, BrandRefusal::TooManyLinks { count: 7 })
        }),
    ];
    for (brand, expected) in cases {
        match problem(&branded(&brand)) {
            Problem::Brand(refusal) => assert!(expected(&refusal), "{brand}: {refusal}"),
            other => panic!("{brand}: {other}"),
        }
    }
    let bad = r#"{"label":"Help","href":"http://help.example.com/"}"#;
    let refused = problem(&branded(&format!("{{\"links\":[{link},{bad}]}}")));
    assert!(
        matches!(
            refused,
            Problem::Brand(BrandRefusal::Link {
                at: 1,
                refusal: LinkRefusal::Href
            })
        ),
        "{refused}"
    );
}
