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
    let refused = outcome(&hosted_with(r#""identity":["preferred_username"]"#));
    assert!(refused.starts_with("hosted.identity must be"), "{refused}");
}

#[test]
fn a_teams_key_given_as_a_list_is_refused() {
    let refused = outcome(&hosted_with(r#""teams":["/etc/flare/teams.json"]"#));
    assert!(refused.starts_with("hosted.teams must be"), "{refused}");
}

#[test]
fn a_usage_key_given_as_a_list_is_refused() {
    let refused = outcome(&hosted_with(r#""usage":["signed in"]"#));
    assert!(refused.starts_with("hosted.usage must be"), "{refused}");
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
