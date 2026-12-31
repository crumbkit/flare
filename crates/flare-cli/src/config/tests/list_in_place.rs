//! A JSON list where the config needs an object is refused, at every
//! object of the file. serde reads a list into a derived struct by
//! position, so each case gives the list that would fill the object's
//! keys in order, and the config would be accepted if the list were read.

use super::super::parse;

/// The hosted section's opening, before its other keys.
const SITE: &str = r#""hosted":{"origin":"https://flare.example.com","listen":"0.0.0.0:8080","stores":{"region":"eu-west-1","table":"flare-shares","bucket":"flare-files"}}"#;

/// An `oidc` section with a domain rule.
const OIDC: &str = r#""oidc":{"issuer":"https://accounts.google.com","client_id":"abc","client_secret_file":"/run/secrets/google","admit":{"domain":"example.com"}}"#;

/// A `proxy` section with a domain rule.
const PROXY: &str = r#""proxy":{"issuer":"https://sso.example.com","audience":"flare","jwks_url":"https://sso.example.com/.well-known/jwks.json","cookie":"proxy_token","algorithms":["RS256"],"admit":{"domain":"example.com"}}"#;

/// The refusal of a `hosted.identity` that is neither form.
const IDENTITY_REFUSAL: &str = r#"hosted.identity must be "email" or {"username_claim": "<claim>"}, where the claim is 1 to 64 letters, digits, dots, hyphens, underscores or colons"#;

/// The refusal of a `hosted.teams` that is none of its forms.
const TEAMS_REFUSAL: &str = r#"hosted.teams must be "stored", {"file": "<absolute path>"} or {"object": "teams/<name>"}, where the object is in the stores bucket"#;

/// What parsing `text` gives: `accepted`, or the refusal's text.
fn outcome(text: &str) -> String {
    match parse(text) {
        Ok(_) => "accepted".to_owned(),
        Err(problem) => problem.to_string(),
    }
}

/// `text` with its first `from` replaced by `to`, which must be there.
fn swap(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "{from} is not in {text}");
    text.replacen(from, to, 1)
}

/// A hosted site that signs in with [`OIDC`].
fn oidc_site() -> String {
    format!("{{{SITE},{OIDC}}}")
}

/// A hosted site that signs in with [`PROXY`].
fn proxy_site() -> String {
    format!("{{{SITE},{PROXY}}}")
}

/// [`oidc_site`] with `extra` added to its hosted section.
fn hosted_with(extra: &str) -> String {
    swap(&oidc_site(), "\"origin\"", &format!("{extra},\"origin\""))
}

/// Asserts that `text` is refused with `<at> must be an object`.
fn refused_as_not_an_object(text: &str, at: &str) {
    assert_eq!(outcome(text), format!("{at} must be an object"), "{text}");
}

#[test]
fn the_whole_file_given_as_a_list_is_refused() {
    refused_as_not_an_object("[null,null,null,null,null]", "the config");
}

#[test]
fn a_hosted_section_given_as_a_list_is_refused() {
    let list = r#""hosted":["https://flare.example.com","0.0.0.0:8080",{"region":"eu-west-1","table":"flare-shares","bucket":"flare-files"},null,null,null,null,null,null,null,null,null,null,null]"#;
    refused_as_not_an_object(&format!("{{{list},{OIDC}}}"), "hosted");
}

#[test]
fn a_stores_key_given_as_a_list_is_refused() {
    let text = swap(
        &oidc_site(),
        r#"{"region":"eu-west-1","table":"flare-shares","bucket":"flare-files"}"#,
        r#"["eu-west-1","flare-shares","flare-files"]"#,
    );
    refused_as_not_an_object(&text, "hosted.stores");
}

#[test]
fn a_names_key_given_as_a_list_is_refused() {
    refused_as_not_an_object(&hosted_with(r#""names":["Flare"]"#), "hosted.names");
}

#[test]
fn an_identity_given_as_a_list_is_refused() {
    assert_eq!(
        outcome(&hosted_with(r#""identity":["preferred_username"]"#)),
        IDENTITY_REFUSAL
    );
}

#[test]
fn a_teams_key_given_as_a_list_is_refused() {
    for list in [r#"["/etc/flare/teams.json"]"#, r#"["teams/staff.json"]"#] {
        let text = hosted_with(&format!(r#""teams":{list}"#));
        assert_eq!(outcome(&text), TEAMS_REFUSAL, "{list}");
    }
}

#[test]
fn a_usage_key_given_as_a_list_is_refused() {
    assert_eq!(
        outcome(&hosted_with(r#""usage":["signed in"]"#)),
        r#"hosted.usage must be {"readers": "signed in"} or {"readers": "admins"}"#
    );
}

#[test]
fn a_brand_given_as_a_list_is_refused() {
    refused_as_not_an_object(&hosted_with(r#""brand":["Acme"]"#), "hosted.brand");
}

#[test]
fn an_oidc_section_given_as_a_list_is_refused() {
    let list = r#""oidc":["https://accounts.google.com","abc","/run/secrets/google",{"domain":"example.com"}]"#;
    refused_as_not_an_object(&format!("{{{SITE},{list}}}"), "oidc");
}

#[test]
fn an_oidc_admit_rule_given_as_a_list_is_refused() {
    let text = swap(
        &oidc_site(),
        r#"{"domain":"example.com"}"#,
        r#"[null,null,"example.com",null]"#,
    );
    refused_as_not_an_object(&text, "oidc.admit");
}

#[test]
fn an_oidc_email_entry_given_as_a_list_is_refused() {
    let text = swap(
        &oidc_site(),
        r#"{"domain":"example.com"}"#,
        r#"{"emails":[["ana@example.com","google:ana"]]}"#,
    );
    refused_as_not_an_object(&text, "oidc.admit.emails[0]");
}

#[test]
fn a_proxy_section_given_as_a_list_is_refused() {
    let list = r#""proxy":["https://sso.example.com","flare","https://sso.example.com/.well-known/jwks.json","proxy_token",["RS256"],null,{"domain":"example.com"},null,null]"#;
    refused_as_not_an_object(&format!("{{{SITE},{list}}}"), "proxy");
}

#[test]
fn a_proxy_admit_rule_given_as_a_list_is_refused() {
    let text = swap(
        &proxy_site(),
        r#"{"domain":"example.com"}"#,
        r#"[null,null,"example.com",null]"#,
    );
    refused_as_not_an_object(&text, "proxy.admit");
}

#[test]
fn a_proxy_username_entry_given_as_a_list_is_refused() {
    let site = swap(
        &proxy_site(),
        "\"origin\"",
        r#""identity":{"username_claim":"preferred_username"},"creators":"anyone admitted","origin""#,
    );
    let text = swap(
        &site,
        r#"{"domain":"example.com"}"#,
        r#"{"usernames":[["ana","ana"]]}"#,
    );
    refused_as_not_an_object(&text, "proxy.admit.usernames[0]");
}

#[test]
fn a_client_section_given_as_a_list_is_refused() {
    refused_as_not_an_object(
        r#"{"client":["https://flare.example.com",["/usr/local/bin/sso-token"],null]}"#,
        "client",
    );
}

#[test]
fn a_log_section_given_as_a_list_is_refused() {
    refused_as_not_an_object(r#"{"log":[true]}"#, "log");
}

#[test]
fn an_unknown_key_in_an_admit_rule_or_an_email_entry_keeps_its_refusal() {
    let rule = "expected one of `emails`, `usernames`, `domain`, `anyone`";
    for (text, expected) in [
        (
            swap(&oidc_site(), r#"{"domain""#, r#"{"extra":1,"domain""#),
            format!("oidc.admit.extra: unknown field `extra`, {rule}"),
        ),
        (
            swap(&proxy_site(), r#"{"domain""#, r#"{"extra":1,"domain""#),
            format!("proxy.admit.extra: unknown field `extra`, {rule}"),
        ),
        (
            swap(
                &oidc_site(),
                r#"{"domain":"example.com"}"#,
                r#"{"emails":[{"email":"ana@example.com","extra":1,"principal":"google:ana"}]}"#,
            ),
            "oidc.admit.emails[0].extra: unknown field `extra`, expected `email` or `principal`"
                .to_owned(),
        ),
    ] {
        assert_eq!(outcome(&text), expected, "{text}");
    }
}

/// What parsing `text` gives, with every detail of a parsed config.
fn read(text: &str) -> String {
    format!("{:?}", parse(text))
}

#[test]
fn a_null_section_reads_as_an_absent_one() {
    let site = oidc_site();
    let proxied = proxy_site();
    let rule = r#"{"domain":"example.com"}"#;
    for (absent, null) in [
        ("{}".to_owned(), r#"{"hosted":null}"#.to_owned()),
        ("{}".to_owned(), r#"{"oidc":null}"#.to_owned()),
        ("{}".to_owned(), r#"{"proxy":null}"#.to_owned()),
        ("{}".to_owned(), r#"{"client":null}"#.to_owned()),
        ("{}".to_owned(), r#"{"log":null}"#.to_owned()),
        (site.clone(), format!("{{{SITE},{OIDC},\"proxy\":null}}")),
        (proxied.clone(), format!("{{{SITE},{PROXY},\"oidc\":null}}")),
        (
            site.clone(),
            format!("{{{SITE},{OIDC},\"client\":null,\"log\":null}}"),
        ),
        (site.clone(), hosted_with(r#""identity":null"#)),
        (site.clone(), hosted_with(r#""teams":null"#)),
        (site.clone(), hosted_with(r#""usage":null"#)),
        (
            site.clone(),
            swap(
                &site,
                rule,
                r#"{"emails":null,"usernames":null,"domain":"example.com"}"#,
            ),
        ),
        (
            proxied.clone(),
            swap(
                &proxied,
                rule,
                r#"{"emails":null,"usernames":null,"domain":"example.com"}"#,
            ),
        ),
    ] {
        assert_eq!(read(&null), read(&absent), "{null}");
    }
    assert!(parse(&site).is_ok_and(|config| config.site.is_some()));
    assert!(parse(&proxied).is_ok_and(|config| config.site.is_some()));
}

#[test]
fn an_admit_rule_given_as_null_an_empty_list_or_an_empty_object_is_refused() {
    let rule = r#"{"domain":"example.com"}"#;
    for (site, key) in [(oidc_site(), "oidc.admit"), (proxy_site(), "proxy.admit")] {
        for (value, expected) in [
            ("null", format!("{key} must be an object")),
            ("[]", format!("{key} must be an object")),
            (
                "{}",
                format!("{key} must hold exactly one of emails, domain or anyone"),
            ),
        ] {
            let text = swap(&site, rule, value);
            assert_eq!(outcome(&text), expected, "{text}");
        }
    }
}
