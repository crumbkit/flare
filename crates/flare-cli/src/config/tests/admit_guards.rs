//! The two refusals that an admit rule of anyone brings, the usage page
//! open to every signed-in person and a site without `hosted.creators`,
//! for every admit form under both sign-ins: only `anyone: true` brings
//! them, and every other form is admitted or refused for its own rule.

use super::super::parse;
use super::{HOSTED, hosted_with};

const USAGE_REFUSAL: &str = "hosted.usage readers \"signed in\" would show the usage page to anyone, because admit is anyone; set readers to \"admins\".";

const CREATORS_REFUSAL: &str = "an admit rule of anyone needs hosted.creators, the addresses that may share, or the value \"anyone admitted\" to let every admitted person share";

/// Each admit form, and whether it admits anyone.
const FORMS: [(&str, bool); 5] = [
    (
        r#"{"emails":[{"email":"ana@example.com","principal":"google:ana"}]}"#,
        false,
    ),
    (r#"{"domain":"example.com"}"#, false),
    (r#"{"anyone":true}"#, true),
    (r#"{"anyone":false}"#, false),
    (r#"{"domain":"example.com","anyone":true}"#, false),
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
