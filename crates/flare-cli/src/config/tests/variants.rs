//! Each refusal of a config can be told apart by its `Problem` variant, and
//! keeps its wording.

use super::super::{OidcKey, Problem, parse};
use super::{HOSTED, hosted_with};

/// The refusal of `text`, which must be refused.
fn problem(text: &str) -> Problem {
    match parse(text) {
        Err(problem) => problem,
        Ok(_) => panic!("{text} was accepted"),
    }
}

/// A proxy sign-in config.
const PROXY: &str = r#"{"hosted":{"origin":"https://flare.example.com","listen":"0.0.0.0:8080","stores":{"region":"eu-west-1","table":"flare-shares","bucket":"flare-files"}},"proxy":{"issuer":"https://sso.example.com","audience":"flare","jwks_url":"https://sso.example.com/.well-known/jwks.json","cookie":"proxy_token","algorithms":["RS256"],"admit":{"domain":"example.com"}}}"#;

/// The `oidc` section of [`HOSTED`].
const OIDC: &str = r#""oidc":{"issuer":"https://accounts.google.com","client_id":"abc","client_secret_file":"/run/secrets/google","admit":{"domain":"example.com"}}"#;

#[test]
fn a_proxy_section_without_a_hosted_section_is_its_own_variant() {
    let alone = r#"{"proxy":{"issuer":"https://sso.example.com","audience":"flare","jwks_url":"https://sso.example.com/.well-known/jwks.json","cookie":"proxy_token","algorithms":["RS256"],"admit":{"domain":"example.com"}}}"#;
    let refused = problem(alone);
    assert!(matches!(refused, Problem::ProxyWithoutHosted), "{refused}");
    assert_eq!(
        refused.to_string(),
        "a proxy section needs a hosted section, because only the hosted site signs people in through a proxy"
    );
}

#[test]
fn both_or_neither_sign_in_section_is_one_variant_that_says_which() {
    let both = PROXY.replacen("\"proxy\":", &format!("{OIDC},\"proxy\":"), 1);
    let neither = r#"{"hosted":{"origin":"https://flare.example.com","listen":"0.0.0.0:8080"}}"#;
    for (text, expected, word) in [(both.as_str(), true, "both"), (neither, false, "neither")] {
        let refused = problem(text);
        assert!(
            matches!(refused, Problem::SignInSections { both } if both == expected),
            "{refused}"
        );
        assert_eq!(
            refused.to_string(),
            format!(
                "a hosted section takes exactly one of oidc and proxy, and this file has {word}"
            )
        );
    }
}

#[test]
fn a_bad_origin_or_listen_address_is_its_own_variant() {
    let origin = problem(&HOSTED.replace("https://Flare.Example.com", "http://flare.example.com"));
    assert!(matches!(origin, Problem::Origin(_)), "{origin}");
    assert!(
        origin
            .to_string()
            .starts_with("hosted.origin is not valid: "),
        "{origin}"
    );
    let listen = problem(&HOSTED.replace("0.0.0.0:8080", "8080"));
    assert!(matches!(listen, Problem::Listen), "{listen}");
    assert_eq!(
        listen.to_string(),
        "hosted.listen must be an IP address and a port, such as 0.0.0.0:8080 or [::]:8080"
    );
}

#[test]
fn a_missing_or_relative_secret_file_is_its_own_variant() {
    let missing = problem(&HOSTED.replace(r#""client_secret_file":"/run/secrets/google","#, ""));
    assert!(matches!(missing, Problem::NoSecretFile), "{missing}");
    assert_eq!(
        missing.to_string(),
        "a hosted section needs oidc.client_secret_file, the absolute path of the file that holds the client secret, because a host has no Keychain"
    );
    let relative = problem(&HOSTED.replace("/run/secrets/google", "secrets/google"));
    assert!(
        matches!(relative, Problem::SecretFileNotAbsolute),
        "{relative}"
    );
    assert_eq!(
        relative.to_string(),
        "oidc.client_secret_file must be an absolute path"
    );
}

#[test]
fn a_bad_client_id_is_the_oidc_variant_naming_the_key() {
    let refused = problem(&HOSTED.replace(r#""client_id":"abc""#, r#""client_id":"""#));
    assert!(
        matches!(
            refused,
            Problem::Oidc {
                key: OidcKey::ClientId,
                ..
            }
        ),
        "{refused}"
    );
}

#[test]
fn each_section_that_words_its_own_refusals_has_a_variant() {
    let identity = problem(&hosted_with(r#""identity":{"username_claim":""}"#));
    assert!(matches!(identity, Problem::Identity(_)), "{identity}");
    let admit = problem(&HOSTED.replace(r#"{"domain":"example.com"}"#, r#"{"emails":[]}"#));
    assert!(matches!(admit, Problem::Admit(_)), "{admit}");
    let proxy = problem(&PROXY.replace(r#"["RS256"]"#, r#"["HS256"]"#));
    assert!(matches!(proxy, Problem::Proxy(_)), "{proxy}");
    let usage = problem(&hosted_with(r#""usage":{"readers":"admins"}"#));
    assert!(matches!(usage, Problem::Usage(_)), "{usage}");
    let sharing = problem(&hosted_with(r#""creators":["ana"]"#));
    assert!(matches!(sharing, Problem::Sharing(_)), "{sharing}");
    let client = problem(
        r#"{"client":{"server":"http://flare.example.com","token_command":["/usr/local/bin/sso-token"]}}"#,
    );
    assert!(matches!(client, Problem::Client(_)), "{client}");
}
