use crate::config::{Site, parse};
use flare_core::Person;
use flare_server::UsageReaders;

const HOSTED: &str = r#"{"hosted":{"origin":"https://flare.example.com","listen":"0.0.0.0:8080"},"oidc":{"issuer":"https://accounts.google.com","client_id":"abc","client_secret_file":"/run/secrets/google","admit":{"domain":"example.com","reach":"everything"}}}"#;

const STORES: &str =
    r#""stores":{"region":"eu-west-1","table":"flare-shares","bucket":"flare-files"}"#;

fn hosted_with(extra: &str) -> String {
    HOSTED.replacen("\"origin\"", &format!("{extra},\"origin\""), 1)
}

fn readers(extra: &str) -> Option<UsageReaders> {
    let Site::Hosted(hosted) = parse(&hosted_with(extra)).unwrap().site else {
        panic!("a hosted config");
    };
    hosted.usage.map(|readers| *readers)
}

fn refusal(extra: &str) -> String {
    match parse(&hosted_with(extra)) {
        Err(crate::config::Problem::Invalid(message)) => message,
        Ok(_) => panic!("{extra} was accepted"),
    }
}

#[test]
fn without_hosted_usage_the_page_is_off() {
    assert_eq!(readers(STORES), None);
}

#[test]
fn readers_signed_in_opens_the_page_to_everyone_signed_in() {
    let extra = format!(r#"{STORES},"usage":{{"readers":"signed in"}}"#);
    assert_eq!(readers(&extra), Some(UsageReaders::SignedIn));
}

#[test]
fn readers_admins_opens_the_page_to_the_listed_admins() {
    let extra = format!(
        r#"{STORES},"usage":{{"readers":"admins"}},"admins":["Ana@Example.com","jo@example.com"]"#
    );
    let ana = Person::try_from("ana@example.com").unwrap();
    let jo = Person::try_from("jo@example.com").unwrap();
    assert_eq!(readers(&extra), Some(UsageReaders::Admins(vec![ana, jo])));
}

#[test]
fn hosted_usage_without_hosted_stores_is_refused_naming_the_key() {
    let message = refusal(r#""usage":{"readers":"signed in"}"#);
    assert!(
        message.contains("hosted.usage needs hosted.stores"),
        "{message}"
    );
}

#[test]
fn any_other_readers_value_or_key_is_refused_naming_hosted_usage() {
    for usage in [
        r#"{"readers":"everyone"}"#,
        r#"{"readers":"signed in","extra":1}"#,
        r#"{}"#,
        r#""signed in""#,
    ] {
        let message = refusal(&format!(r#"{STORES},"usage":{usage}"#));
        assert!(message.contains("hosted.usage"), "{usage}: {message}");
    }
}

#[test]
fn readers_admins_without_hosted_admins_is_refused_naming_hosted_admins() {
    let message = refusal(&format!(r#"{STORES},"usage":{{"readers":"admins"}}"#));
    assert!(message.contains("hosted.admins"), "{message}");
}

#[test]
fn a_bad_admin_an_empty_list_or_more_than_100_admins_is_refused_without_the_value() {
    let many: Vec<String> = (0..101).map(|n| format!("\"p{n}@example.com\"")).collect();
    for admins in [
        r#"["not an address"]"#.to_owned(),
        "[]".to_owned(),
        r#""ana@example.com""#.to_owned(),
        format!("[{}]", many.join(",")),
    ] {
        let extra = format!(r#"{STORES},"usage":{{"readers":"admins"}},"admins":{admins}"#);
        let message = refusal(&extra);
        assert!(message.contains("hosted.admins"), "{admins}: {message}");
        assert!(!message.contains("not an address"), "{message}");
    }
}

/// The hosted config with `extra` in its hosted section, whose sign-in
/// admits `admit` in place of the example.com domain.
fn admitting(admit: &str, extra: &str) -> String {
    hosted_with(extra).replace(r#"{"domain":"example.com","reach":"everything"}"#, admit)
}

const ANYONE: &str = r#"{"anyone":true,"reach":"everything"}"#;

const CREATORS: &str = r#""creators":["ana@example.com"]"#;

#[test]
fn readers_signed_in_on_a_site_that_admits_anyone_is_refused_naming_hosted_usage() {
    let extra = format!(r#"{STORES},{CREATORS},"usage":{{"readers":"signed in"}}"#);
    let message = match parse(&admitting(ANYONE, &extra)) {
        Err(crate::config::Problem::Invalid(message)) => message,
        Ok(_) => panic!("readers \"signed in\" was accepted on a site that admits anyone"),
    };
    assert_eq!(
        message,
        "hosted.usage readers \"signed in\" would show the usage page to anyone, because admit is anyone; set readers to \"admins\"."
    );
}

/// A proxy sign-in config, which admits the example.com domain, with
/// `extra` in its hosted section.
fn proxy_with(extra: &str) -> String {
    format!(
        r#"{{"hosted":{{{extra},"origin":"https://flare.example.com","listen":"0.0.0.0:8080"}},"proxy":{{"issuer":"https://sso.example.com","audience":"flare","jwks_url":"https://sso.example.com/.well-known/jwks.json","cookie":"proxy_token","algorithms":["RS256"],"admit":{{"domain":"example.com","reach":"everything"}},"sign_in_url":"https://sso.example.com/sign-in"}}}}"#
    )
}

#[test]
fn an_admit_rule_of_anyone_false_with_readers_signed_in_is_refused_naming_the_admit_rule() {
    let not_anyone = r#"{"anyone":false,"reach":"everything"}"#;
    let extra = format!(r#"{STORES},{CREATORS},"usage":{{"readers":"signed in"}}"#);
    let domain = r#"{"domain":"example.com","reach":"everything"}"#;
    let rule = "admit.anyone must be true; to admit fewer people, list emails or a domain";
    for (config, expected) in [
        (admitting(not_anyone, &extra), format!("oidc.{rule}")),
        (
            proxy_with(&extra).replace(domain, not_anyone),
            format!("proxy.admit: proxy.{rule}"),
        ),
    ] {
        let message = match parse(&config) {
            Err(crate::config::Problem::Invalid(message)) => message,
            Ok(_) => panic!("admit.anyone false was accepted: {config}"),
        };
        assert_eq!(message, expected);
    }
    // The twin: the same proxy config admitting the domain is accepted.
    let Site::Hosted(hosted) = parse(&proxy_with(&extra)).unwrap().site else {
        panic!("a hosted config");
    };
    assert_eq!(
        hosted.usage.map(|readers| *readers),
        Some(UsageReaders::SignedIn)
    );
}

#[test]
fn readers_admins_on_a_site_that_admits_anyone_is_admitted() {
    let extra = format!(
        r#"{STORES},{CREATORS},"usage":{{"readers":"admins"}},"admins":["ana@example.com"]"#
    );
    let Site::Hosted(hosted) = parse(&admitting(ANYONE, &extra)).unwrap().site else {
        panic!("a hosted config");
    };
    let ana = Person::try_from("ana@example.com").unwrap();
    assert_eq!(
        hosted.usage.map(|readers| *readers),
        Some(UsageReaders::Admins(vec![ana]))
    );
}

#[test]
fn readers_signed_in_on_a_site_that_admits_a_list_of_addresses_is_admitted() {
    let list =
        r#"{"emails":[{"email":"ana@example.com","principal":"google:ana","reach":"everything"}]}"#;
    let extra = format!(r#"{STORES},"usage":{{"readers":"signed in"}}"#);
    let Site::Hosted(hosted) = parse(&admitting(list, &extra)).unwrap().site else {
        panic!("a hosted config");
    };
    assert_eq!(
        hosted.usage.map(|readers| *readers),
        Some(UsageReaders::SignedIn)
    );
}
