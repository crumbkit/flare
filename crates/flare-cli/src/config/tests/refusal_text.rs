//! A refusal of a config names the key path and repeats no value from the
//! file: each scalar of a full config in turn takes a marker, and the
//! wording of serde's refusals is flare's own.

use super::super::parse;
use serde_json::{Value, json};

/// A marker that no refusal may repeat, put where the config expects
/// something other than text.
const MARKER: &str = "MARKER-7f3a";

/// The marker put where the config expects text.
const NUMBER: u64 = 9137;

/// A hosted site that signs in with OpenID Connect and sets every key.
fn oidc_site() -> Value {
    json!({
        "hosted": {
            "origin": "https://flare.example.com",
            "listen": "127.0.0.1:8080",
            "stores": {"region": "eu-west-1", "table": "flare-shares", "bucket": "flare-files"},
            "creators": ["ana@example.com", "@example.com"],
            "names": {"ana": "ana@example.com"},
            "get_flare": "https://get.example.com/",
            "content_origin": "https://usercontent.example.org",
            "identity": "email",
            "everyone_signed_in": true,
            "teams": "stored",
            "usage": {"readers": "admins"},
            "admins": ["ana@example.com"],
            "brand": {
                "name": "Acme",
                "accent": "#2b7a63",
                "links": [{"label": "Handbook", "href": "https://handbook.example.com/", "new_tab": true}]
            },
            "no_access": "ask_owner"
        },
        "oidc": {
            "issuer": "https://accounts.google.com",
            "client_id": "abc",
            "client_secret_file": "/run/secrets/google",
            "admit": {"emails": [{"email": "ana@example.com", "principal": "google:ana"}]}
        },
        "client": {
            "server": "https://flare.example.com",
            "token_command": ["/usr/local/bin/sso-token", "--fresh"],
            "token_deadline_seconds": 20
        },
        "log": {"metrics": true}
    })
}

/// A hosted site behind a single sign-on proxy that admits anyone.
fn proxy_site() -> Value {
    json!({
        "hosted": {
            "origin": "https://flare.example.com",
            "listen": "127.0.0.1:8080",
            "stores": {"region": "eu-west-1", "table": "flare-shares", "bucket": "flare-files"},
            "creators": "anyone admitted",
            "teams": {"file": "/etc/flare/teams.json"},
            "no_access": "not_found"
        },
        "proxy": {
            "issuer": "https://sso.example.com",
            "audience": "flare",
            "jwks_url": "https://sso.example.com/.well-known/jwks.json",
            "cookie": "proxy_token",
            "algorithms": ["RS256"],
            "identity_claim": "email",
            "admit": {"anyone": true},
            "sign_in_url": "https://sso.example.com/sign-in",
            "sign_out_url": "https://sso.example.com/sign-out"
        }
    })
}

/// One step of a key path: a key or a list index.
#[derive(Clone)]
enum Step {
    Key(String),
    Index(usize),
}

/// The key path of `steps` as a refusal writes it, such as
/// `oidc.admit.emails[0].email`.
fn written(steps: &[Step]) -> String {
    let mut text = String::new();
    for step in steps {
        match step {
            Step::Key(key) if text.is_empty() => text.push_str(key),
            Step::Key(key) => {
                text.push('.');
                text.push_str(key);
            }
            Step::Index(index) => text.push_str(&format!("[{index}]")),
        }
    }
    text
}

/// The key path of every scalar in `value`.
fn scalars(value: &Value, at: &[Step], found: &mut Vec<Vec<Step>>) {
    let mut deeper = |step: Step, value: &Value| {
        let mut path = at.to_vec();
        path.push(step);
        scalars(value, &path, found);
    };
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                deeper(Step::Key(key.clone()), value);
            }
        }
        Value::Array(items) => {
            for (index, value) in items.iter().enumerate() {
                deeper(Step::Index(index), value);
            }
        }
        _ => found.push(at.to_vec()),
    }
}

/// The value at `steps` in `value`.
fn at<'v>(value: &'v mut Value, steps: &[Step]) -> &'v mut Value {
    steps.iter().fold(value, |value, step| match step {
        Step::Key(key) => &mut value[key.as_str()],
        Step::Index(index) => &mut value[*index],
    })
}

#[test]
fn both_full_sites_are_admitted() {
    for site in [oidc_site(), proxy_site()] {
        assert!(parse(&site.to_string()).is_ok(), "{site}");
    }
}

#[test]
fn a_marker_in_any_scalar_is_refused_naming_its_key_without_repeating_the_marker() {
    for site in [oidc_site(), proxy_site()] {
        let mut leaves = Vec::new();
        scalars(&site, &[], &mut leaves);
        assert!(leaves.len() > 15, "{}", leaves.len());
        for steps in leaves {
            let mut changed = site.clone();
            let leaf = at(&mut changed, &steps);
            *leaf = if leaf.is_string() {
                json!(NUMBER)
            } else {
                json!(MARKER)
            };
            let path = written(&steps);
            let message = match parse(&changed.to_string()) {
                Err(problem) => problem.to_string(),
                Ok(_) => panic!("{path} with a marker was accepted"),
            };
            assert!(!message.contains(MARKER), "{path}: {message}");
            assert!(!message.contains(&NUMBER.to_string()), "{path}: {message}");
            let named = (2..=steps.len()).any(|end| message.contains(&written(&steps[..end])));
            assert!(named, "{path}: {message}");
        }
    }
}

/// The refusal of the OpenID Connect site with `key` of the hosted
/// section set to `value`, or taken out when `value` is `None`.
fn hosted_refusal(key: &str, value: Option<Value>) -> String {
    let mut site = oidc_site();
    let hosted = site["hosted"].as_object_mut().unwrap();
    match value {
        Some(value) => hosted.insert(key.to_owned(), value),
        None => hosted.remove(key),
    };
    match parse(&site.to_string()) {
        Err(problem) => problem.to_string(),
        Ok(_) => panic!("{key} was accepted"),
    }
}

#[test]
fn a_value_of_the_wrong_kind_is_refused_naming_the_key_and_the_kind_it_must_be() {
    assert_eq!(
        hosted_refusal("everyone_signed_in", Some(json!("yes"))),
        "hosted.everyone_signed_in must be true or false"
    );
    assert_eq!(
        hosted_refusal("origin", Some(json!(5))),
        "hosted.origin must be text"
    );
    assert_eq!(
        hosted_refusal("names", Some(json!(["ana"]))),
        "hosted.names must be an object"
    );
    let mut twin = oidc_site();
    twin["hosted"]["everyone_signed_in"] = json!(false);
    assert!(parse(&twin.to_string()).is_ok(), "{twin}");
}

#[test]
fn a_no_access_value_flare_does_not_know_keeps_flares_own_refusal() {
    assert_eq!(
        hosted_refusal("no_access", Some(json!("never"))),
        "hosted.no_access must be \"not_found\", which shows a person without access the not-found page, or \"ask_owner\", which lets them ask the owner for access"
    );
}

#[test]
fn an_unknown_key_with_a_line_break_is_refused_on_one_line_quoted_and_escaped() {
    let message = hosted_refusal("a\nb", Some(json!(1)));
    assert!(!message.contains('\n'), "{message}");
    assert!(
        message.starts_with(r#"hosted["a\nb"]: unknown field "a\nb", expected one of `origin`"#),
        "{message}"
    );
}

#[test]
fn a_hosted_section_without_origin_is_refused_naming_the_section_and_the_key() {
    assert_eq!(
        hosted_refusal("origin", None),
        "hosted: missing field `origin`"
    );
}

#[test]
fn a_negative_deadline_is_refused_as_a_whole_number_of_0_or_more_and_20_is_admitted() {
    let mut site = oidc_site();
    site["client"]["token_deadline_seconds"] = json!(-5);
    let message = parse(&site.to_string())
        .err()
        .map(|problem| problem.to_string());
    assert_eq!(
        message.as_deref(),
        Some("client.token_deadline_seconds must be a whole number of 0 or more")
    );
    assert!(parse(&oidc_site().to_string()).is_ok());
}

#[test]
fn a_stores_refusal_keeps_flare_aws_words_after_the_key_path() {
    let mut site = oidc_site();
    site["hosted"]["stores"]["region"] = json!(NUMBER);
    let message = parse(&site.to_string())
        .err()
        .map(|problem| problem.to_string());
    assert_eq!(
        message.as_deref(),
        Some("hosted.stores.region: the hosted config's region must be text")
    );
}

#[test]
fn a_config_that_is_not_an_object_is_refused_naming_the_config() {
    let message = parse("5").err().map(|problem| problem.to_string());
    assert_eq!(message.as_deref(), Some("the config must be an object"));
    assert!(parse("{}").is_ok());
}

#[test]
fn a_key_with_a_quote_is_quoted_and_escaped_in_the_key_path() {
    assert_eq!(
        hosted_refusal("names", Some(json!({"a\"b": 5}))),
        r#"hosted.names["a\"b"] must be text"#
    );
}
