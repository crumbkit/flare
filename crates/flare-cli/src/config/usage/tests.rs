use crate::config::parse;
use flare_core::Person;
use flare_server::UsageReaders;

const HOSTED: &str = r#"{"hosted":{"origin":"https://flare.example.com","listen":"0.0.0.0:8080","stores":{"region":"eu-west-1","table":"flare-shares","bucket":"flare-files"}},"oidc":{"issuer":"https://accounts.google.com","client_id":"abc","client_secret_file":"/run/secrets/google","admit":{"domain":"example.com"}}}"#;

fn hosted_with(extra: &str) -> String {
    if extra.is_empty() {
        return HOSTED.to_owned();
    }
    HOSTED.replacen("\"origin\"", &format!("{extra},\"origin\""), 1)
}

fn readers(extra: &str) -> Option<UsageReaders> {
    let Some(hosted) = parse(&hosted_with(extra)).unwrap().site else {
        panic!("a hosted config");
    };
    hosted.usage.map(|readers| *readers)
}

fn refusal(extra: &str) -> String {
    match parse(&hosted_with(extra)) {
        Err(problem) => problem.to_string(),
        Ok(_) => panic!("{extra} was accepted"),
    }
}

#[test]
fn without_hosted_usage_the_page_is_off() {
    assert_eq!(readers(""), None);
}

#[test]
fn readers_signed_in_opens_the_page_to_everyone_signed_in() {
    let extra = r#""usage":{"readers":"signed in"}"#;
    assert_eq!(readers(extra), Some(UsageReaders::SignedIn));
}

#[test]
fn readers_admins_opens_the_page_to_the_listed_admins() {
    let extra = r#""usage":{"readers":"admins"},"admins":["Ana@Example.com","jo@example.com"]"#;
    let ana = Person::try_from("ana@example.com").unwrap();
    let jo = Person::try_from("jo@example.com").unwrap();
    assert_eq!(readers(extra), Some(UsageReaders::Admins(vec![ana, jo])));
}

#[test]
fn any_other_readers_value_or_key_is_refused_naming_hosted_usage() {
    for usage in [
        r#"{"readers":"everyone"}"#,
        r#"{"readers":"signed in","extra":1}"#,
        r#"{}"#,
        r#""signed in""#,
    ] {
        let message = refusal(&format!(r#""usage":{usage}"#));
        assert!(message.contains("hosted.usage"), "{usage}: {message}");
    }
}

#[test]
fn readers_admins_without_hosted_admins_is_refused_naming_hosted_admins() {
    let message = refusal(r#""usage":{"readers":"admins"}"#);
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
        let extra = format!(r#""usage":{{"readers":"admins"}},"admins":{admins}"#);
        let message = refusal(&extra);
        assert!(message.contains("hosted.admins"), "{admins}: {message}");
        assert!(!message.contains("not an address"), "{message}");
    }
}

/// The hosted config with `extra` in its hosted section, whose sign-in
/// admits `admit` in place of the example.com domain.
fn admitting(admit: &str, extra: &str) -> String {
    hosted_with(extra).replace(r#"{"domain":"example.com"}"#, admit)
}

const ANYONE: &str = r#"{"anyone":true}"#;

const CREATORS: &str = r#""creators":["ana@example.com"]"#;

#[test]
fn readers_signed_in_on_a_site_that_admits_anyone_is_refused_naming_hosted_usage() {
    let extra = format!(r#"{CREATORS},"usage":{{"readers":"signed in"}}"#);
    let message = match parse(&admitting(ANYONE, &extra)) {
        Err(problem) => problem.to_string(),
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
        r#"{{"hosted":{{{extra},"origin":"https://flare.example.com","listen":"0.0.0.0:8080","stores":{{"region":"eu-west-1","table":"flare-shares","bucket":"flare-files"}}}},"proxy":{{"issuer":"https://sso.example.com","audience":"flare","jwks_url":"https://sso.example.com/.well-known/jwks.json","cookie":"proxy_token","algorithms":["RS256"],"admit":{{"domain":"example.com"}},"sign_in_url":"https://sso.example.com/sign-in"}}}}"#
    )
}

#[test]
fn an_admit_rule_of_anyone_false_with_readers_signed_in_is_refused_naming_the_admit_rule() {
    let not_anyone = r#"{"anyone":false}"#;
    let extra = format!(r#"{CREATORS},"usage":{{"readers":"signed in"}}"#);
    let domain = r#"{"domain":"example.com"}"#;
    let rule = "admit.anyone must be true; to admit fewer people, list emails or a domain";
    for (config, expected) in [
        (admitting(not_anyone, &extra), format!("oidc.{rule}")),
        (
            proxy_with(&extra).replace(domain, not_anyone),
            format!("proxy.{rule}"),
        ),
    ] {
        let message = match parse(&config) {
            Err(problem) => problem.to_string(),
            Ok(_) => panic!("admit.anyone false was accepted: {config}"),
        };
        assert_eq!(message, expected);
    }
    // The twin: the same proxy config admitting the domain is accepted.
    let Some(hosted) = parse(&proxy_with(&extra)).unwrap().site else {
        panic!("a hosted config");
    };
    assert_eq!(
        hosted.usage.map(|readers| *readers),
        Some(UsageReaders::SignedIn)
    );
}

#[test]
fn readers_admins_on_a_site_that_admits_anyone_is_admitted() {
    let extra =
        format!(r#"{CREATORS},"usage":{{"readers":"admins"}},"admins":["ana@example.com"]"#);
    let Some(hosted) = parse(&admitting(ANYONE, &extra)).unwrap().site else {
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
    let list = r#"{"emails":[{"email":"ana@example.com","principal":"google:ana"}]}"#;
    let extra = r#""usage":{"readers":"signed in"}"#;
    let Some(hosted) = parse(&admitting(list, extra)).unwrap().site else {
        panic!("a hosted config");
    };
    assert_eq!(
        hosted.usage.map(|readers| *readers),
        Some(UsageReaders::SignedIn)
    );
}

/// The hosted section of [`HOSTED`] with `extra` in it.
fn section(extra: &str) -> crate::config::HostedSection {
    let file: serde_json::Value = serde_json::from_str(&hosted_with(extra)).unwrap();
    serde_json::from_value(file["hosted"].clone()).unwrap()
}

#[test]
fn readers_signed_in_is_refused_under_the_parsed_anyone_rule_and_admitted_under_a_list_or_domain() {
    use flare_auth_oidc::{Admit, AllowEntry, AllowList, DomainRule, WorkspaceDomain};
    use flare_core::{IdentityKind, PrincipalId};
    let section = section(r#""usage":{"readers":"signed in"}"#);
    let kind = IdentityKind::Email;
    let refused = super::usage(&section, &Admit::Anyone, kind).map(|_| ());
    assert_eq!(
        refused,
        Err("hosted.usage readers \"signed in\" would show the usage page to anyone, because admit is anyone; set readers to \"admins\".".to_owned())
    );
    let ana = AllowEntry::new(
        kind.person("ana@example.com").unwrap(),
        PrincipalId::try_from("google:ana").unwrap(),
    );
    let domain = DomainRule::new(WorkspaceDomain::try_from("example.com").unwrap());
    for admit in [
        Admit::Emails(AllowList::new(vec![ana]).unwrap()),
        Admit::Domain(domain),
    ] {
        let readers = super::usage(&section, &admit, kind).unwrap();
        assert_eq!(
            readers.map(|readers| *readers),
            Some(UsageReaders::SignedIn)
        );
    }
}
