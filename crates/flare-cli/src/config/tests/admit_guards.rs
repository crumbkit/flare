//! The two refusals that an admit rule of anyone brings, the usage page
//! open to every signed-in person and a site without `hosted.creators`,
//! for every admit form under both sign-ins: only `anyone: true` brings
//! them, and every other form is admitted or refused for its own rule.

use super::super::parse;
use super::{HOSTED, hosted_with};

const USAGE_REFUSAL: &str = "hosted.usage readers \"signed in\" would show the usage page to anyone, because admit is anyone; set readers to \"admins\".";

const CREATORS_REFUSAL: &str = "an admit rule of anyone needs hosted.creators, the addresses that may share, or the value \"anyone admitted\" to let every admitted person share";

/// Each admit form, and whether it admits anyone.
const FORMS: [(&str, bool); 7] = [
    (
        r#"{"emails":[{"email":"ana@example.com","principal":"google:ana"}]}"#,
        false,
    ),
    (r#"{"domain":"example.com"}"#, false),
    (r#"{"anyone":true}"#, true),
    (r#"{"anyone":false}"#, false),
    (r#"{"domain":"example.com","anyone":true}"#, false),
    (
        r#"{"usernames":[{"username":"ana","principal":"ana"}]}"#,
        false,
    ),
    (r#"{}"#, false),
];

/// The forms that neither sign-in takes under the email kind.
const REFUSED: [&str; 4] = [
    r#"{"anyone":false}"#,
    r#"{"domain":"example.com","anyone":true}"#,
    r#"{"usernames":[{"username":"ana","principal":"ana"}]}"#,
    r#"{}"#,
];

/// A proxy sign-in config, which admits the example.com domain.
const PROXY: &str = r#"{"hosted":{"origin":"https://flare.example.com","listen":"0.0.0.0:8080","stores":{"region":"eu-west-1","table":"flare-shares","bucket":"flare-files"}},"proxy":{"issuer":"https://sso.example.com","audience":"flare","jwks_url":"https://sso.example.com/.well-known/jwks.json","cookie":"proxy_token","algorithms":["RS256"],"admit":{"domain":"example.com"}}}"#;

/// The oidc and the proxy config with `extra` in the hosted section and
/// `admit` as the admit rule.
fn sites(admit: &str, extra: &str) -> [String; 2] {
    let domain = r#"{"domain":"example.com"}"#;
    let proxy = if extra.is_empty() {
        PROXY.to_owned()
    } else {
        PROXY.replacen("\"origin\"", &format!("{extra},\"origin\""), 1)
    };
    [
        hosted_with(extra).replacen(domain, admit, 1),
        proxy.replacen(domain, admit, 1),
    ]
}

/// The refusal of `text`, or `None` when it is admitted.
fn refusal(text: &str) -> Option<String> {
    parse(text).err().map(|problem| problem.to_string())
}

#[test]
fn readers_signed_in_is_refused_only_under_an_admit_rule_of_anyone_true() {
    let extra = r#""creators":["ana@example.com"],"usage":{"readers":"signed in"}"#;
    for (admit, anyone) in FORMS {
        for site in sites(admit, extra) {
            let refused = refusal(&site);
            assert_eq!(
                refused.as_deref() == Some(USAGE_REFUSAL),
                anyone,
                "{site}: {refused:?}"
            );
        }
    }
}

#[test]
fn a_site_without_creators_is_refused_only_under_an_admit_rule_of_anyone_true() {
    for (admit, anyone) in FORMS {
        for site in sites(admit, "") {
            let refused = refusal(&site);
            assert_eq!(
                refused.as_deref() == Some(CREATORS_REFUSAL),
                anyone,
                "{site}: {refused:?}"
            );
        }
    }
}

#[test]
fn a_list_or_a_domain_rule_admits_both_without_creators_and_with_readers_signed_in() {
    let extra = r#""usage":{"readers":"signed in"}"#;
    for (admit, _) in &FORMS[..2] {
        for site in sites(admit, extra).into_iter().chain(sites(admit, "")) {
            assert_eq!(refusal(&site), None, "{site}");
        }
    }
    assert!(HOSTED.contains(r#"{"domain":"example.com"}"#));
}

#[test]
fn a_form_that_is_not_one_rule_flare_takes_is_refused_naming_the_admit_rule() {
    let extra = r#""creators":["ana@example.com"],"usage":{"readers":"signed in"}"#;
    for admit in REFUSED {
        for site in sites(admit, extra).into_iter().chain(sites(admit, "")) {
            let refused = refusal(&site).unwrap_or_default();
            assert!(
                refused.starts_with("oidc.admit") || refused.starts_with("proxy.admit"),
                "{site}: {refused}"
            );
        }
    }
}

#[test]
fn an_admit_rule_of_anyone_true_with_creators_and_admin_readers_is_admitted() {
    let extra =
        r#""creators":"anyone admitted","usage":{"readers":"admins"},"admins":["ana@example.com"]"#;
    for site in sites(r#"{"anyone":true}"#, extra) {
        assert_eq!(refusal(&site), None, "{site}");
    }
}

#[test]
fn under_the_username_kind_only_anyone_true_brings_the_two_refusals() {
    let identity = r#""identity":{"username_claim":"preferred_username"}"#;
    let usernames = r#"{"usernames":[{"username":"ana","principal":"ana"}]}"#;
    let signed_in = format!(r#"{identity},"creators":["ana"],"usage":{{"readers":"signed in"}}"#);
    let [_, anyone_usage] = sites(r#"{"anyone":true}"#, &signed_in);
    let [_, anyone_creators] = sites(r#"{"anyone":true}"#, identity);
    assert_eq!(refusal(&anyone_usage).as_deref(), Some(USAGE_REFUSAL));
    assert_eq!(refusal(&anyone_creators).as_deref(), Some(CREATORS_REFUSAL));
    let [_, listed_usage] = sites(usernames, &signed_in);
    let [_, listed_creators] = sites(usernames, identity);
    assert_eq!(refusal(&listed_usage), None, "{listed_usage}");
    assert_eq!(refusal(&listed_creators), None, "{listed_creators}");
}
