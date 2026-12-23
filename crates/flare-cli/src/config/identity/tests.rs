//! `hosted.identity` and `hosted.everyone_signed_in`: how a hosted site
//! names people, which admit list each sign-in takes under each kind, and
//! whether an everyone grant under an `anyone` rule opens to every
//! signed-in person. Each refusal has a twin that shows the admitted case.

use super::super::{Hosted, SignIn, parse};
use flare_auth_oidc::{AdmitRefusal, Identity};
use flare_core::contract::block_on;
use flare_core::{IdentityKind, Person, RecipientError, Recipients as _};

const HOSTED: &str = r#"{"hosted":{"origin":"https://flare.example.com","listen":"0.0.0.0:8080","stores":{"region":"eu-west-1","table":"flare-shares","bucket":"flare-files"}},"oidc":{"issuer":"https://accounts.google.com","client_id":"abc","client_secret_file":"/run/secrets/google","admit":{"anyone":true}}}"#;

const PROXY: &str = r#"{"hosted":{"origin":"https://flare.example.com","listen":"0.0.0.0:8080","stores":{"region":"eu-west-1","table":"flare-shares","bucket":"flare-files"}},"proxy":{"issuer":"https://sso.example.com","audience":"flare","jwks_url":"https://sso.example.com/.well-known/jwks.json","cookie":"proxy_token","algorithms":["RS256"],"admit":{"usernames":[{"username":"ana","principal":"ana"}]}}}"#;

/// The admit rule of [`PROXY`], which lists usernames.
const USERNAME_LIST: &str = r#""admit":{"usernames":[{"username":"ana","principal":"ana"}]}"#;

const USERNAMES: &str = r#""identity":{"username_claim":"preferred_username"}"#;

/// `hosted.creators` that lets everyone the `anyone` rule admits share,
/// which a share API under that rule needs written out.
const ANYONE: &str = r#""creators":"anyone admitted""#;

/// `config` with `extra` added to its hosted section.
fn with(config: &str, extra: &str) -> String {
    config.replacen("\"origin\"", &format!("{extra},\"origin\""), 1)
}

fn hosted(text: &str) -> Hosted {
    match parse(text) {
        Ok(config) => match config.site {
            Some(hosted) => hosted,
            None => panic!("no hosted site"),
        },
        Err(problem) => panic!("refused: {problem}"),
    }
}

fn refusal(text: &str) -> String {
    match parse(text) {
        Err(problem) => problem.to_string(),
        Ok(_) => panic!("accepted: {text}"),
    }
}

fn identity(hosted: &Hosted) -> &Identity {
    match &hosted.sign_in {
        SignIn::Oidc { config, .. } => config.identity(),
        SignIn::Proxy(config) => config.identity(),
    }
}

#[test]
fn a_hosted_site_names_people_by_email_and_keeps_everyone_grants_bounded_by_default() {
    let site = hosted(&with(HOSTED, r#""creators":"anyone admitted""#));
    assert_eq!(identity(&site), &Identity::Email);
    let sharing = site.sharing;
    assert!(!sharing.everyone_signed_in);
    let named = hosted(&with(HOSTED, &format!(r#"{ANYONE},"identity":"email""#)));
    assert_eq!(identity(&named), &Identity::Email);
}

#[test]
fn a_username_claim_names_people_by_username_in_the_oidc_sign_in() {
    let site = hosted(&with(HOSTED, &format!("{ANYONE},{USERNAMES}")));
    assert_eq!(identity(&site).kind(), IdentityKind::Username);
    let Identity::Username(claim) = identity(&site) else {
        panic!("the username kind");
    };
    assert_eq!(claim.as_str(), "preferred_username");
}

#[test]
fn a_malformed_hosted_identity_is_refused_naming_the_key() {
    for bad in [
        r#""identity":"username""#,
        r#""identity":7"#,
        r#""identity":{"username_claim":""}"#,
        r#""identity":{"username_claim":"a b"}"#,
        r#""identity":{"claim":"preferred_username"}"#,
        r#""identity":{"username_claim":"sub","extra":1}"#,
    ] {
        let message = refusal(&with(HOSTED, bad));
        assert!(message.contains("hosted.identity"), "{bad}: {message}");
    }
}

#[test]
fn a_proxy_identity_claim_beside_a_username_claim_is_refused() {
    let both =
        with(PROXY, USERNAMES).replacen("\"admit\"", "\"identity_claim\":\"upn\",\"admit\"", 1);
    let message = refusal(&both);
    assert!(message.contains("proxy.identity_claim"), "{message}");
    assert!(message.contains("username_claim"), "{message}");
    // The twins: either alone is accepted.
    let claim_alone = PROXY
        .replacen("\"admit\"", "\"identity_claim\":\"upn\",\"admit\"", 1)
        .replace(USERNAME_LIST, ADDRESS_LIST);
    assert_eq!(identity(&hosted(&claim_alone)), &Identity::Email);
    let usernames = hosted(&with(PROXY, USERNAMES));
    assert_eq!(identity(&usernames).kind(), IdentityKind::Username);
}

/// An admit rule that lists addresses.
const ADDRESS_LIST: &str = r#""admit":{"emails":[{"email":"ana@example.com","principal":"ana"}]}"#;

/// `config` with its admit rule replaced by `rule`, a whole `"admit":{...}`.
/// The fixtures hold no brace inside a string, so counting braces finds the
/// rule's end.
fn admitting(config: &str, rule: &str) -> String {
    let start = config.find("\"admit\":").expect("an admit rule");
    let mut depth = 0;
    let mut end = start;
    for (at, character) in config[start..].char_indices() {
        match character {
            '{' => depth += 1,
            '}' if depth == 1 => {
                end = start + at + 1;
                break;
            }
            '}' => depth -= 1,
            _ => {}
        }
    }
    format!("{}{rule}{}", &config[..start], &config[end..])
}

fn proxy_rule(hosted: &Hosted) -> &flare_auth_oidc::Admit {
    match &hosted.sign_in {
        SignIn::Proxy(config) => config.admit(),
        SignIn::Oidc { .. } => panic!("not a proxy sign-in"),
    }
}

#[test]
fn a_proxy_site_under_a_username_claim_admits_the_usernames_its_usernames_list_names() {
    let site = hosted(&with(PROXY, USERNAMES));
    let rule = proxy_rule(&site);
    let ana = Person::try_from("ana").unwrap();
    assert_eq!(rule.admits(&ana, None, None), Ok(()));
    let bo = Person::try_from("bo").unwrap();
    assert_eq!(rule.admits(&bo, None, None), Err(AdmitRefusal::NotListed));
}

#[test]
fn a_proxy_site_under_a_username_claim_refuses_an_emails_list_naming_proxy_admit_usernames() {
    let emails = admitting(
        &with(PROXY, USERNAMES),
        r#""admit":{"emails":[{"email":"ana","principal":"ana"}]}"#,
    );
    let message = refusal(&emails);
    assert!(message.contains("proxy.admit.emails"), "{message}");
    assert!(message.contains("proxy.admit.usernames"), "{message}");
    assert!(
        message.contains(r#"{"username", "principal"}"#),
        "{message}"
    );
    // The twin: the same site with a usernames list loads.
    assert!(parse(&with(PROXY, USERNAMES)).is_ok());
}

#[test]
fn a_proxy_site_under_the_email_kind_refuses_a_usernames_list_naming_proxy_admit_emails() {
    for site in [PROXY.to_owned(), with(PROXY, r#""identity":"email""#)] {
        let message = refusal(&site);
        assert!(message.contains("proxy.admit.usernames"), "{message}");
        assert!(message.contains("username_claim"), "{message}");
        assert!(message.contains("proxy.admit.emails"), "{message}");
        // The twin: the same site with an emails list of addresses loads.
        let addresses = hosted(&admitting(&site, ADDRESS_LIST));
        let ana = Person::try_from("ana@example.com").unwrap();
        assert_eq!(proxy_rule(&addresses).admits(&ana, None, None), Ok(()));
    }
}

#[test]
fn an_oidc_usernames_list_is_refused_under_either_kind_naming_oidc_admit_emails() {
    let usernames = admitting(HOSTED, USERNAME_LIST);
    for site in [
        with(&usernames, ANYONE),
        with(&usernames, &format!("{ANYONE},{USERNAMES}")),
    ] {
        let message = refusal(&site);
        assert!(message.contains("oidc.admit.usernames"), "{message}");
        assert!(message.contains("verified address"), "{message}");
        assert!(message.contains("oidc.admit.emails"), "{message}");
    }
    // The twin: an emails list of addresses loads under either kind.
    let addresses = admitting(HOSTED, ADDRESS_LIST);
    for site in [
        with(&addresses, ANYONE),
        with(&addresses, &format!("{ANYONE},{USERNAMES}")),
    ] {
        assert!(parse(&site).is_ok(), "{site}");
    }
}

#[test]
fn a_list_entry_with_the_other_lists_key_is_refused_naming_that_key() {
    let site = with(PROXY, USERNAMES);
    let email_key = admitting(
        &site,
        r#""admit":{"usernames":[{"email":"ana","principal":"ana"}]}"#,
    );
    let message = refusal(&email_key);
    assert!(message.contains("`email`"), "{message}");
    let username_key = admitting(
        PROXY,
        r#""admit":{"emails":[{"username":"ana@example.com","principal":"ana"}]}"#,
    );
    let message = refusal(&username_key);
    assert!(message.contains("`username`"), "{message}");
    // The twins: each list with its own key loads.
    assert!(parse(&site).is_ok());
    assert!(parse(&admitting(PROXY, ADDRESS_LIST)).is_ok());
}

#[test]
fn a_proxy_rule_with_both_lists_or_none_is_refused_naming_the_lists_it_accepts() {
    let both = r#""admit":{"emails":[{"email":"ana@example.com","principal":"ana"}],"usernames":[{"username":"ana","principal":"ana"}]}"#;
    let username_site = with(PROXY, USERNAMES);
    for site in [
        admitting(&username_site, both),
        admitting(&username_site, r#""admit":{}"#),
    ] {
        let message = refusal(&site);
        assert!(
            message.contains("proxy.admit must hold exactly one of usernames, domain or anyone"),
            "{message}"
        );
    }
    for site in [admitting(PROXY, both), admitting(PROXY, r#""admit":{}"#)] {
        let message = refusal(&site);
        assert!(
            message.contains("proxy.admit must hold exactly one of emails, domain or anyone"),
            "{message}"
        );
    }
    // The twin: one list loads.
    assert!(parse(&username_site).is_ok());
}

#[test]
fn a_usernames_list_that_is_empty_or_names_someone_twice_is_refused() {
    let site = with(PROXY, USERNAMES);
    for (rule, problem) in [
        (r#""admit":{"usernames":[]}"#, "names no one"),
        (
            r#""admit":{"usernames":[{"username":"ana","principal":"ana"},{"username":"ana","principal":"bo"}]}"#,
            "names one person twice",
        ),
        (
            r#""admit":{"usernames":[{"username":"ana","principal":"ana"},{"username":"bo","principal":"ana"}]}"#,
            "names one principal twice",
        ),
        (
            r#""admit":{"usernames":[{"username":"ana@example.com","principal":"ana"}]}"#,
            "proxy.admit.usernames",
        ),
    ] {
        let message = refusal(&admitting(&site, rule));
        assert!(
            message.contains("proxy.admit.usernames"),
            "{rule}: {message}"
        );
        assert!(message.contains(problem), "{rule}: {message}");
    }
    // The twin: two different people with two principals load.
    let two = admitting(
        &site,
        r#""admit":{"usernames":[{"username":"ana","principal":"ana"},{"username":"bo","principal":"bo"}]}"#,
    );
    assert!(parse(&two).is_ok());
}

#[test]
fn everyone_signed_in_reaches_the_share_api() {
    let on = hosted(&with(
        HOSTED,
        r#""creators":"anyone admitted","everyone_signed_in":true"#,
    ));
    assert!(on.sharing.everyone_signed_in);
    let not_a_bool = refusal(&with(
        HOSTED,
        r#""creators":"anyone admitted","everyone_signed_in":"yes""#,
    ));
    assert!(!not_a_bool.is_empty());
}

#[test]
fn under_the_username_kind_names_and_creators_hold_usernames_and_refuse_addresses() {
    let site = hosted(&with(
        HOSTED,
        &format!(r#"{USERNAMES},"creators":["ana","@example.com"],"names":{{"boss":"ana"}}"#),
    ));
    let sharing = site.sharing;
    let ana = Person::try_from("ana").unwrap();
    assert_eq!(
        block_on(sharing.recipients.resolve("boss")),
        Ok(ana.clone())
    );
    assert_eq!(
        block_on(sharing.recipients.resolve("bo")),
        Ok(Person::try_from("bo").unwrap())
    );
    assert_eq!(
        block_on(sharing.recipients.resolve("bo@example.com")),
        Err(RecipientError::NotAUsername)
    );
    for bad in [
        format!(r#"{USERNAMES},"creators":["ana@example.com"]"#),
        format!(r#"{USERNAMES},"creators":"anyone admitted","names":{{"boss":"ana@example.com"}}"#),
    ] {
        assert!(parse(&with(HOSTED, &bad)).is_err(), "{bad}");
    }
    // The twin: the email kind keeps taking addresses.
    let emails = hosted(&with(
        HOSTED,
        r#""creators":["ana@example.com"],"names":{"boss":"ana@example.com"}"#,
    ));
    let recipients = emails.sharing.recipients;
    assert_eq!(
        block_on(recipients.resolve("boss")),
        Ok(Person::try_from("ana@example.com").unwrap())
    );
}
