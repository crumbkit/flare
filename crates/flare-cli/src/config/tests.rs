use super::{HostedCreators, NoAccess, OidcKey, Problem, SignIn, TeamsSource, parse};
use flare_server::PublicOrigin;

/// An `oidc` section with a domain rule and no `hosted` section.
const OIDC_DOMAIN: &str = r#"{"oidc":{"issuer":"https://accounts.google.com","client_id":"abc.apps.googleusercontent.com","admit":{"domain":"example.com"}}}"#;

/// An `oidc` section with an email list and no `hosted` section.
const OIDC_EMAILS: &str = r#"{"oidc":{"issuer":"https://accounts.google.com","client_id":"abc","admit":{"emails":[{"email":"a@example.com","principal":"google:a"},{"email":"b@example.com","principal":"google:b"}]}}}"#;

/// The hosted section that [`DOMAIN`] and [`EMAILS`] start with.
const SITE: &str = r#"{"hosted":{"origin":"https://flare.example.com","listen":"127.0.0.1:8080","stores":{"region":"eu-west-1","table":"flare-shares","bucket":"flare-files"}},"#;

const DOMAIN: &str = r#"{"hosted":{"origin":"https://flare.example.com","listen":"127.0.0.1:8080","stores":{"region":"eu-west-1","table":"flare-shares","bucket":"flare-files"}},"oidc":{"issuer":"https://accounts.google.com","client_id":"abc.apps.googleusercontent.com","client_secret_file":"/run/secrets/google","admit":{"domain":"example.com"}}}"#;

const EMAILS: &str = r#"{"hosted":{"origin":"https://flare.example.com","listen":"127.0.0.1:8080","stores":{"region":"eu-west-1","table":"flare-shares","bucket":"flare-files"}},"oidc":{"issuer":"https://accounts.google.com","client_id":"abc","client_secret_file":"/run/secrets/google","admit":{"emails":[{"email":"a@example.com","principal":"google:a"},{"email":"b@example.com","principal":"google:b"}]}}}"#;

#[test]
fn an_empty_object_or_a_client_section_alone_has_no_site() {
    assert!(parse("{}").unwrap().site.is_none());
    let client = parse(
        r#"{"client":{"server":"https://flare.example.com","token_command":["/usr/local/bin/sso-token"]}}"#,
    )
    .unwrap();
    assert!(client.site.is_none());
    assert!(client.client.is_some());
}

#[test]
fn a_domain_rule_and_an_email_list_each_give_an_oidc_config() {
    for text in [DOMAIN, EMAILS] {
        assert!(text.starts_with(SITE), "{text}");
        let Some(hosted) = parse(text).unwrap().site else {
            panic!("a hosted config");
        };
        assert!(matches!(hosted.sign_in, SignIn::Oidc { .. }));
    }
}

#[test]
fn an_unknown_key_is_refused_at_every_level() {
    for text in [
        r#"{"colour":"blue"}"#,
        &DOMAIN.replacen("\"issuer\"", "\"extra\":1,\"issuer\"", 1),
        &DOMAIN.replacen("\"domain\"", "\"extra\":1,\"domain\"", 1),
        &EMAILS.replacen("\"principal\"", "\"extra\":1,\"principal\"", 1),
    ] {
        assert!(matches!(parse(text), Err(Problem::Shape(_))), "{text}");
    }
}

#[test]
fn a_client_secret_is_refused_naming_the_secret_file_and_without_its_value() {
    let text = DOMAIN.replacen(
        "\"issuer\"",
        "\"client_secret\":\"s3cret-value\",\"issuer\"",
        1,
    );
    let top = r#"{"client_secret":"s3cret-value"}"#;
    for text in [text.as_str(), top] {
        let problem = parse(text).expect_err("a client_secret key was accepted");
        let message = problem.to_string();
        assert!(matches!(problem, Problem::ClientSecret), "{message}");
        assert_eq!(
            message,
            "it holds a client_secret key; remove it and keep the secret in the file that oidc.client_secret_file names"
        );
        assert!(!message.contains("s3cret-value"), "{message}");
    }
}

#[test]
fn a_config_with_oidc_and_no_hosted_section_is_refused() {
    for text in [OIDC_DOMAIN, OIDC_EMAILS] {
        let problem =
            parse(text).expect_err("an oidc section without a hosted section was accepted");
        assert!(matches!(problem, Problem::OidcWithoutHosted), "{problem}");
        assert_eq!(
            problem.to_string(),
            "the oidc section signs people in to a hosted site, and this config has no hosted section: delete the oidc section, or add a hosted section"
        );
    }
}

#[test]
fn a_wrongly_shaped_hand_read_key_is_refused_naming_it_without_its_value() {
    for (extra, key) in [
        (
            r#""identity":{"username_claim":"sub","extra":"v4lue"}"#,
            "hosted.identity",
        ),
        (r#""identity":"v4lue""#, "hosted.identity"),
        (
            r#""teams":{"file":"/a","object":"v4lue"}"# as &str,
            "hosted.teams",
        ),
        (r#""creators":["a@example.com",7]"#, "hosted.creators"),
        (r#""creators":"v4lue""#, "hosted.creators"),
        (r#""no_access":"v4lue""#, "hosted.no_access"),
        (r#""usage":{"readers":"v4lue"}"#, "hosted.usage"),
        (
            r#""usage":{"readers":"admins"},"admins":"v4lue""#,
            "hosted.admins",
        ),
    ] {
        let message = invalid(&hosted_with(extra));
        assert!(message.contains(key), "{extra}: {message}");
        assert!(!message.contains("v4lue"), "{extra}: {message}");
    }
}

#[test]
fn values_that_the_oidc_types_refuse_are_refused() {
    for text in [
        DOMAIN.replace("\"example.com\"", "\"\""),
        EMAILS.replace("a@example.com", "not-an-email"),
        EMAILS.replace("google:a", "bad principal"),
    ] {
        assert!(matches!(parse(&text), Err(Problem::Admit(_))), "{text}");
    }
    let http = DOMAIN.replace("https://accounts.google.com", "http://accounts.google.com");
    assert!(
        matches!(
            parse(&http),
            Err(Problem::Oidc {
                key: OidcKey::Issuer,
                ..
            })
        ),
        "{http}"
    );
}

#[test]
fn text_that_is_not_json_is_invalid() {
    assert!(matches!(
        parse("{ not json"),
        Err(Problem::NotJson { line: 1, .. })
    ));
    assert!(matches!(parse("[]"), Err(Problem::Shape(_))));
}

pub(super) const HOSTED: &str = r#"{"hosted":{"origin":"https://Flare.Example.com","listen":"0.0.0.0:8080","stores":{"region":"eu-west-1","table":"flare-shares","bucket":"flare-files"}},"oidc":{"issuer":"https://accounts.google.com","client_id":"abc","client_secret_file":"/run/secrets/google","admit":{"domain":"example.com"}}}"#;

fn invalid(text: &str) -> String {
    match parse(text) {
        Err(problem) => problem.to_string(),
        Ok(_) => panic!("{text} was accepted"),
    }
}

#[test]
fn a_hosted_section_parses_with_its_origin_listen_address_secret_file_and_callback() {
    let Some(hosted) = parse(HOSTED).unwrap().site else {
        panic!("a hosted config");
    };
    assert_eq!(hosted.origin.as_str(), "https://flare.example.com");
    assert_eq!(hosted.listen, "0.0.0.0:8080".parse().unwrap());
    let SignIn::Oidc {
        config,
        secret_file,
    } = &hosted.sign_in
    else {
        panic!("an OpenID Connect sign-in");
    };
    assert_eq!(
        secret_file,
        &std::path::PathBuf::from("/run/secrets/google")
    );
    assert_eq!(
        config.redirect_uri().as_str(),
        "https://flare.example.com/auth/oidc/callback"
    );
}

#[test]
fn an_http_origin_or_one_with_a_path_is_refused_naming_hosted_origin() {
    for origin in [
        "http://flare.example.com",
        "https://flare.example.com/",
        "https://flare.example.com/flare",
    ] {
        let message = invalid(&HOSTED.replace("https://Flare.Example.com", origin));
        assert!(message.contains("hosted.origin"), "{origin}: {message}");
    }
}

#[test]
fn a_listen_value_that_is_not_an_address_and_port_is_refused_naming_hosted_listen() {
    for listen in ["8080", "localhost:8080", "0.0.0.0"] {
        let message = invalid(&HOSTED.replace("0.0.0.0:8080", listen));
        assert!(message.contains("hosted.listen"), "{listen}: {message}");
    }
    assert!(parse(&HOSTED.replace("0.0.0.0:8080", "[::]:8080")).is_ok());
}

#[test]
fn a_hosted_section_without_oidc_is_refused_naming_oidc() {
    let message =
        invalid(r#"{"hosted":{"origin":"https://flare.example.com","listen":"0.0.0.0:8080"}}"#);
    assert!(message.contains("oidc"), "{message}");
}

#[test]
fn a_hosted_section_without_a_client_secret_file_is_refused_naming_the_key() {
    let message = invalid(&HOSTED.replace(r#""client_secret_file":"/run/secrets/google","#, ""));
    assert!(message.contains("oidc.client_secret_file"), "{message}");
}

#[test]
fn a_relative_client_secret_file_is_refused_and_an_absolute_one_is_admitted() {
    let message = invalid(&HOSTED.replace("/run/secrets/google", "secrets/google"));
    assert!(message.contains("oidc.client_secret_file"), "{message}");
    assert!(parse(HOSTED).is_ok());
}

#[test]
fn an_unknown_key_in_the_hosted_section_is_refused() {
    let text = HOSTED.replace(r#""listen""#, r#""tls":true,"listen""#);
    assert!(matches!(parse(&text), Err(Problem::Shape(_))));
}

/// The hosted config with `extra` added to its hosted section.
pub(super) fn hosted_with(extra: &str) -> String {
    if extra.is_empty() {
        return HOSTED.to_owned();
    }
    HOSTED.replacen("\"origin\"", &format!("{extra},\"origin\""), 1)
}

/// The hosted config with `extra` in its hosted section, admitting anyone.
fn anyone_with(extra: &str) -> String {
    hosted_with(extra).replace(r#"{"domain":"example.com"}"#, r#"{"anyone":true}"#)
}

#[test]
fn a_hosted_section_with_stores_serves_the_share_api_and_every_admitted_person_may_share() {
    let Some(hosted) = parse(&hosted_with("")).unwrap().site else {
        panic!("a hosted config");
    };
    let sharing = hosted.sharing;
    assert_eq!(sharing.stores.table().as_str(), "flare-shares");
    assert!(
        matches!(sharing.creators, HostedCreators::All(_)),
        "{:?}",
        sharing.creators
    );
}

/// The refusal of a hosted section without `stores`, in the words of
/// `flare::config::invalid`'s problem.
const NO_STORES: &str = "the hosted section has no stores: add hosted.stores, which names the DynamoDB table and the S3 bucket that hold a hosted site's shares";

#[test]
fn a_hosted_section_without_stores_is_refused_whatever_other_keys_it_holds() {
    let bare = HOSTED.replacen(
        r#","stores":{"region":"eu-west-1","table":"flare-shares","bucket":"flare-files"}"#,
        "",
        1,
    );
    let with = |extra: &str| bare.replacen("\"origin\"", &format!("{extra},\"origin\""), 1);
    for text in [
        bare.clone(),
        with(r#""creators":["ana@example.org"]"#),
        with(r#""teams":{"file":"/etc/flare/teams.json"}"#),
        with(r#""usage":{"readers":"signed in"}"#),
        with(r#""everyone_signed_in":true"#),
    ] {
        let problem = parse(&text).expect_err("a hosted section without stores was accepted");
        assert!(matches!(&problem, Problem::NoStores), "{problem}");
        assert_eq!(problem.to_string(), NO_STORES);
    }
}

#[test]
fn creators_limit_who_may_share() {
    let text = hosted_with(r#""creators":["ana@example.org"]"#);
    let Some(hosted) = parse(&text).unwrap().site else {
        panic!("a hosted config");
    };
    let creators = hosted.sharing.creators;
    let ana = flare_core::Email::try_from("ana@example.org").unwrap();
    let HostedCreators::Listed(list) = creators else {
        panic!("a list: {creators:?}");
    };
    assert_eq!(list, flare_core::CreatorList::only(vec![ana.into()]));
}

#[test]
fn admitting_anyone_without_a_creators_list_is_refused_naming_hosted_creators() {
    let message = invalid(&anyone_with(""));
    assert!(message.contains("hosted.creators"), "{message}");
}

#[test]
fn admitting_anyone_with_a_creators_list_is_admitted() {
    let text = anyone_with(r#""creators":["ana@example.org"]"#);
    assert!(parse(&text).unwrap().site.is_some());
}

#[test]
fn a_creator_that_is_not_an_address_is_refused() {
    let message = invalid(&hosted_with(r#""creators":["ana"]"#));
    assert!(message.contains("hosted.creators"), "{message}");
}

#[test]
fn a_credential_in_the_stores_section_is_refused() {
    let text = HOSTED.replacen(
        r#""bucket":"flare-files""#,
        r#""bucket":"flare-files","secret_access_key":"x""#,
        1,
    );
    assert!(matches!(parse(&text), Err(Problem::Shape(_))));
}

fn creators_of(extra: &str) -> HostedCreators {
    let hosted = match parse(&hosted_with(extra)).unwrap().site {
        Some(hosted) => hosted,
        None => panic!("not hosted"),
    };
    hosted.sharing.creators
}

fn person(address: &str) -> flare_core::Principal {
    flare_core::Principal::with_email(
        flare_core::PrincipalId::try_from(address).unwrap(),
        flare_core::Email::try_from(address).unwrap(),
    )
}

fn may_create(creators: &HostedCreators, address: &str) -> bool {
    use flare_core::Creators as _;
    flare_core::contract::block_on(creators.may_create(&person(address))).unwrap()
}

#[test]
fn a_creators_domain_entry_admits_that_domain_and_an_address_entry_still_works() {
    let creators = creators_of(r#""creators":["@example.com","jo@other.example"]"#);
    assert!(
        matches!(creators, HostedCreators::Listed(_)),
        "{creators:?}"
    );
    assert!(may_create(&creators, "ana@example.com"));
    assert!(may_create(&creators, "jo@other.example"));
    assert!(!may_create(&creators, "ana@other.example"));
    assert!(!may_create(&creators, "ana@mail.example.com"));
}

#[test]
fn the_creators_value_anyone_admitted_lets_every_admitted_person_share() {
    let creators = creators_of(r#""creators":"anyone admitted""#);
    assert!(matches!(creators, HostedCreators::All(_)), "{creators:?}");
    assert!(may_create(&creators, "sam@other.example"));
}

#[test]
fn creators_left_out_under_a_domain_admit_rule_lets_every_admitted_person_share() {
    let Some(hosted) = parse(&hosted_with("")).unwrap().site else {
        panic!("a hosted config");
    };
    let creators = hosted.sharing.creators;
    assert!(matches!(creators, HostedCreators::All(_)), "{creators:?}");
    assert!(may_create(&creators, "ana@example.com"));
}

#[test]
fn anyone_admitted_is_accepted_under_an_anyone_admit_rule() {
    let text = anyone_with(r#""creators":"anyone admitted""#);
    assert!(parse(&text).is_ok());
}

#[test]
fn a_creators_value_that_is_not_a_list_or_anyone_admitted_is_refused_naming_the_key() {
    for extra in [
        r#""creators":"everyone""#,
        r#""creators":["anyone admitted"]"#,
    ] {
        let message = invalid(&hosted_with(extra));
        assert!(message.contains("hosted.creators"), "{message}");
        assert!(message.contains("anyone admitted"), "{message}");
    }
}

#[test]
fn a_bad_creators_domain_entry_is_refused_naming_the_key() {
    for entry in ["@", "@*.example.com", "example.com"] {
        let message = invalid(&hosted_with(&format!(r#""creators":["{entry}"]"#)));
        assert!(message.contains("hosted.creators"), "{message}");
    }
}

#[test]
fn names_map_usernames_to_addresses_for_the_share_api() {
    use flare_core::Recipients as _;
    let text = hosted_with(r#""names":{"ana":"ana@example.com"}"#);
    let Some(hosted) = parse(&text).unwrap().site else {
        panic!("not hosted");
    };
    let recipients = hosted.sharing.recipients;
    let ana = flare_core::contract::block_on(recipients.resolve("ana")).unwrap();
    assert_eq!(ana.as_str(), "ana@example.com");
}

#[test]
fn a_bad_names_entry_is_refused_naming_the_key() {
    for names in [
        r#"{"ana":"not an address"}"#,
        r#"{"":"ana@example.com"}"#,
        r#"{"a@b":"ana@example.com"}"#,
        r#"{"Ana":"ana@example.com"}"#,
        r#"{"team:x":"ana@example.com"}"#,
        r#"{"ana":"Team:Ana@Example.com"}"#,
    ] {
        let message = invalid(&hosted_with(&format!(r#""names":{names}"#)));
        assert!(message.contains("hosted.names"), "{message}");
    }
}

fn open_to_anyone(text: &str) -> bool {
    let Some(hosted) = parse(text).unwrap().site else {
        panic!("not hosted");
    };
    hosted.sharing.open_to_anyone
}

#[test]
fn anyone_admitted_under_an_anyone_admit_rule_is_marked_open_to_anyone() {
    let text = anyone_with(r#""creators":"anyone admitted""#);
    assert!(open_to_anyone(&text));
}

#[test]
fn other_creators_settings_are_not_marked_open_to_anyone() {
    let listed = anyone_with(r#""creators":["ana@example.org"]"#);
    assert!(!open_to_anyone(&listed));
    let domain_rule = hosted_with(r#""creators":"anyone admitted""#);
    assert!(!open_to_anyone(&domain_rule));
}

#[test]
fn log_metrics_is_off_when_the_config_does_not_set_it() {
    assert!(!parse("{}").unwrap().metrics);
    assert!(!parse(DOMAIN).unwrap().metrics);
    assert!(!parse(r#"{"log":{}}"#).unwrap().metrics);
}

#[test]
fn log_metrics_true_turns_the_metric_lines_on() {
    assert!(parse(r#"{"log":{"metrics":true}}"#).unwrap().metrics);
    assert!(!parse(r#"{"log":{"metrics":false}}"#).unwrap().metrics);
    let hosted = r#"{"log":{"metrics":true},"hosted":{"origin":"https://flare.example.com","listen":"127.0.0.1:8080","stores":{"region":"eu-west-1","table":"flare-shares","bucket":"flare-files"}},"oidc":{"issuer":"https://accounts.google.com","client_id":"x","client_secret_file":"/run/secret","admit":{"domain":"example.com"}}}"#;
    let config = parse(hosted).unwrap();
    assert!(config.metrics);
    assert!(config.site.is_some());
}

#[test]
fn a_misspelt_log_key_or_a_metrics_value_that_is_not_a_boolean_is_refused_naming_it() {
    for (text, named) in [
        (r#"{"log":{"metric":true}}"#, "metric"),
        (r#"{"logs":{"metrics":true}}"#, "logs"),
        (
            r#"{"log":{"metrics":"yes"}}"#,
            "log.metrics must be true or false",
        ),
    ] {
        let Err(Problem::Shape(message)) = parse(text) else {
            panic!("{text} was accepted");
        };
        assert!(message.contains(named), "{message}");
    }
}

#[test]
fn a_get_flare_address_is_read_with_the_share_api() {
    let text = hosted_with(r#""get_flare":"https://example.com/flare""#);
    let Some(hosted) = parse(&text).unwrap().site else {
        panic!("a hosted config");
    };
    let get_flare = hosted.sharing.get_flare;
    assert_eq!(
        get_flare.as_ref().map(flare_server::GetFlare::as_str),
        Some("https://example.com/flare")
    );
    let Some(plain) = parse(&hosted_with("")).unwrap().site else {
        panic!("a hosted config");
    };
    assert!(plain.sharing.get_flare.is_none());
}

#[test]
fn a_get_flare_address_that_is_not_an_https_url_with_a_host_is_refused_naming_the_key() {
    for address in [
        "http://example.com/flare",
        "/flare",
        "example.com/flare",
        "not a url",
    ] {
        let message = invalid(&hosted_with(&format!(r#""get_flare":"{address}""#)));
        assert!(message.contains("hosted.get_flare"), "{address}: {message}");
        assert!(!message.contains(address), "{address}: {message}");
    }
}

#[test]
fn a_content_origin_is_read_with_the_share_api() {
    let text = hosted_with(r#""content_origin":"https://content.example.net""#);
    let Some(hosted) = parse(&text).unwrap().site else {
        panic!("a hosted config");
    };
    let origin = hosted.sharing.content_origin;
    assert_eq!(
        origin.as_ref().map(PublicOrigin::as_str),
        Some("https://content.example.net")
    );
    let Some(plain) = parse(&hosted_with("")).unwrap().site else {
        panic!("a hosted config");
    };
    assert!(plain.sharing.content_origin.is_none());
}

#[test]
fn a_content_origin_that_is_not_an_https_origin_or_names_the_site_itself_is_refused() {
    for address in [
        "http://content.example.net",
        "https://content.example.net/path",
        "content.example.net",
        "https://flare.example.com",
    ] {
        let message = invalid(&hosted_with(&format!(r#""content_origin":"{address}""#)));
        assert!(
            message.contains("hosted.content_origin"),
            "{address}: {message}"
        );
        assert!(!message.contains(address), "{address}: {message}");
    }
}

/// The refusal for a hosted config whose content origin is `address`.
fn content_refusal(address: &str) -> String {
    invalid(&hosted_with(&format!(r#""content_origin":"{address}""#)))
}

#[test]
fn a_content_origin_on_the_site_host_with_another_port_is_refused() {
    for address in [
        "https://flare.example.com:8443",
        "https://FLARE.example.com:8443",
    ] {
        let message = content_refusal(address);
        assert!(
            message.contains("hosted.content_origin"),
            "{address}: {message}"
        );
        assert!(message.contains("separate domain"), "{address}: {message}");
    }
}

#[test]
fn a_content_origin_under_the_site_host_is_refused() {
    let message = content_refusal("https://content.flare.example.com");
    assert!(message.contains("hosted.content_origin"), "{message}");
    assert!(message.contains("separate domain"), "{message}");
}

#[test]
fn a_content_origin_above_the_site_host_is_refused() {
    let message = content_refusal("https://example.com");
    assert!(message.contains("hosted.content_origin"), "{message}");
    assert!(message.contains("separate domain"), "{message}");
}

#[test]
fn a_content_origin_whose_host_only_ends_with_the_site_host_text_is_read() {
    let text = hosted_with(r#""content_origin":"https://contentflare.example.com""#);
    let Some(hosted) = parse(&text).unwrap().site else {
        panic!("a hosted config");
    };
    let origin = hosted.sharing.content_origin;
    assert_eq!(
        origin.as_ref().map(PublicOrigin::as_str),
        Some("https://contentflare.example.com")
    );
}

#[test]
fn a_content_origin_with_a_trailing_dot_is_refused() {
    for address in [
        "https://flare.example.com.",
        "https://content.example.net.",
        "https://content.example.net.:8443",
    ] {
        let message = content_refusal(address);
        assert!(
            message.contains("hosted.content_origin"),
            "{address}: {message}"
        );
        assert!(message.contains("a dot"), "{address}: {message}");
        assert!(!message.contains(address), "{address}: {message}");
    }
}

#[test]
fn a_content_origin_without_the_dot_is_read() {
    for address in [
        "https://content.example.net",
        "https://content.example.net:8443",
    ] {
        let text = hosted_with(&format!(r#""content_origin":"{address}""#));
        let Some(hosted) = parse(&text).unwrap().site else {
            panic!("a hosted config");
        };
        let origin = hosted.sharing.content_origin;
        assert_eq!(origin.as_ref().map(PublicOrigin::as_str), Some(address));
    }
}

#[test]
fn a_site_origin_with_a_trailing_dot_is_refused() {
    let text = hosted_with("").replace(
        r#""https://Flare.Example.com""#,
        r#""https://Flare.Example.com.""#,
    );
    assert!(text.contains("https://Flare.Example.com."), "{text}");
    let message = invalid(&text);
    assert!(message.contains("hosted.origin"), "{message}");
    assert!(message.contains("a dot"), "{message}");
}

#[test]
fn a_site_origin_without_the_dot_is_read() {
    let Some(hosted) = parse(&hosted_with("")).unwrap().site else {
        panic!("a hosted config");
    };
    assert_eq!(hosted.origin.as_str(), "https://flare.example.com");
}

/// The teams source of the hosted config with `extra` beside its stores.
fn teams_of(extra: &str) -> TeamsSource {
    let text = hosted_with(extra.trim_start_matches(','));
    let Some(hosted) = parse(&text).unwrap().site else {
        panic!("a hosted config");
    };
    hosted.sharing.teams
}

#[test]
fn teams_left_out_or_stored_keep_flares_own_teams() {
    assert_eq!(teams_of(""), TeamsSource::Stored);
    assert_eq!(teams_of(r#","teams":"stored""#), TeamsSource::Stored);
}

#[test]
fn a_teams_file_or_object_reads_the_deployments_teams_document() {
    assert_eq!(
        teams_of(r#","teams":{"file":"/etc/flare/teams.json"}"#),
        TeamsSource::File(std::path::PathBuf::from("/etc/flare/teams.json"))
    );
    assert_eq!(
        teams_of(r#","teams":{"object":"teams/directory.json"}"#),
        TeamsSource::Object(flare_aws::TeamsObjectKey::try_from("teams/directory.json").unwrap())
    );
}

#[test]
fn a_teams_value_of_another_shape_is_refused_naming_hosted_teams() {
    for value in [
        r#""directory""#,
        "true",
        r#"{"file":"teams.json"}"#,
        r#"{"object":"files/teams.json"}"#,
        r#"{"object":"teams/"}"#,
        r#"{"file":"/etc/flare/teams.json","object":"teams/directory.json"}"#,
        r#"{"url":"https://example.com/teams.json"}"#,
        "{}",
    ] {
        let message = invalid(&hosted_with(&format!(r#""teams":{value}"#)));
        assert!(message.contains("hosted.teams"), "{value}: {message}");
    }
}

#[test]
fn a_hosted_section_without_no_access_gives_a_person_without_access_the_not_found_page() {
    let Some(hosted) = parse(&hosted_with("")).unwrap().site else {
        panic!("a hosted config");
    };
    assert_eq!(hosted.sharing.no_access, NoAccess::NotFound);
}

#[test]
fn no_access_ask_owner_lets_a_person_without_access_ask_the_owner_and_not_found_is_the_default_spelled_out()
 {
    for (value, expected) in [
        ("ask_owner", NoAccess::AskOwner),
        ("not_found", NoAccess::NotFound),
    ] {
        let text = hosted_with(&format!(r#""no_access":"{value}""#));
        let Some(hosted) = parse(&text).unwrap().site else {
            panic!("a hosted config");
        };
        assert_eq!(hosted.sharing.no_access, expected);
    }
}

#[test]
fn a_no_access_value_other_than_the_two_is_refused_naming_the_key_and_both_values() {
    for value in [r#""ask""#, "true", r#""Ask_Owner""#] {
        let message = invalid(&hosted_with(&format!(r#""no_access":{value}"#)));
        assert!(message.contains("hosted.no_access"), "{message}");
        assert!(message.contains("\"not_found\""), "{message}");
        assert!(message.contains("\"ask_owner\""), "{message}");
    }
}

/// The place and the line that `parse` refuses `text` with as a repeated
/// key.
fn repeated(text: &str) -> (String, usize) {
    match parse(text) {
        Err(Problem::RepeatedKey { key, line }) => (key, line),
        Err(other) => panic!("{text} was refused otherwise: {other}"),
        Ok(_) => panic!("{text} was accepted"),
    }
}

#[test]
fn a_second_admit_rule_is_refused_and_does_not_replace_the_first() {
    let rule = r#""admit":{"domain":"example.com"}"#;
    let wider = HOSTED.replacen(rule, &format!(r#"{rule},"admit":{{"anyone":true}}"#), 1);
    assert_eq!(repeated(&wider), ("oidc.admit".to_owned(), 1));
}

#[test]
fn a_key_given_twice_is_refused_at_every_level_naming_its_place() {
    let stores = HOSTED.replacen(
        r#""table":"flare-shares""#,
        r#""table":"prod-table","table":"old-table""#,
        1,
    );
    let names = hosted_with(r#""names":{"ana":"ana@example.com","ana":"bo@example.com"}"#);
    let brand = hosted_with(r#""brand":{"name":"One","name":"Two"}"#);
    let teams = hosted_with(r#""teams":{"file":"/a.json","file":"/b.json"}"#);
    let creators = hosted_with(r#""creators":["a@example.com"],"creators":"anyone admitted""#);
    let listen = HOSTED.replacen(
        r#""listen":"0.0.0.0:8080""#,
        r#""listen":"0.0.0.0:8080","listen":"0.0.0.0:9090""#,
        1,
    );
    let email = EMAILS.replacen(
        r#""email":"a@example.com""#,
        r#""email":"a@example.com","email":"c@example.com""#,
        1,
    );
    let top = DOMAIN.replacen('{', r#"{"log":{},"log":{},"#, 1);
    for (text, key) in [
        (stores, "hosted.stores.table"),
        (names, "hosted.names.ana"),
        (brand, "hosted.brand.name"),
        (teams, "hosted.teams.file"),
        (creators, "hosted.creators"),
        (listen, "hosted.listen"),
        (email, "oidc.admit.emails[0].email"),
        (top, "log"),
    ] {
        assert_eq!(repeated(&text).0, key, "{text}");
    }
}

/// A proxy site that names people by username and lists them under
/// `usernames`.
const PROXY_USERNAMES: &str = r#"{"hosted":{"identity":{"username_claim":"preferred_username"},"origin":"https://flare.example.com","listen":"127.0.0.1:8080","stores":{"region":"eu-west-1","table":"flare-shares","bucket":"flare-files"}},"proxy":{"issuer":"https://sso.example.com","audience":"flare","jwks_url":"https://sso.example.com/.well-known/jwks.json","cookie":"proxy_token","algorithms":["RS256"],"admit":{"usernames":[{"username":"ana","principal":"ana"}]}}}"#;

#[test]
fn a_key_given_twice_in_a_usernames_entry_is_refused_naming_its_place() {
    let twice = PROXY_USERNAMES.replacen(
        r#""username":"ana""#,
        r#""username":"ana","username":"bo""#,
        1,
    );
    assert_eq!(repeated(&twice).0, "proxy.admit.usernames[0].username");
    // The twin: the entry with one username loads.
    let loaded = parse(PROXY_USERNAMES);
    assert!(loaded.is_ok(), "{:?}", loaded.err());
}

#[test]
fn a_repeated_key_is_refused_with_its_line_and_without_either_value() {
    let text = "{\n\"oidc\": {\n\"issuer\": \"https://accounts.google.com\",\n\"client_id\": \"first-client-value\",\n\"client_id\": \"second-client-value\",\n\"admit\": {\"domain\": \"example.com\"}\n}\n}";
    let problem = parse(text).expect_err("a repeated key was accepted");
    let message = problem.to_string();
    assert!(
        matches!(&problem, Problem::RepeatedKey { key, line: 5 } if key == "oidc.client_id"),
        "{message}"
    );
    assert!(message.contains("oidc.client_id"), "{message}");
    assert!(message.contains("line 5"), "{message}");
    assert!(!message.contains("first-client-value"), "{message}");
    assert!(!message.contains("second-client-value"), "{message}");
}

#[test]
fn an_emails_admit_rule_with_an_empty_list_is_refused_because_no_one_could_sign_in() {
    let hosted = HOSTED.replacen(
        r#""admit":{"domain":"example.com"}"#,
        r#""admit":{"emails":[]}"#,
        1,
    );
    assert!(invalid(&hosted).contains("names no one"));
}

#[test]
fn a_key_repeated_in_an_escaped_spelling_is_refused_as_the_same_key() {
    let rule = r#""admit":{"domain":"example.com"}"#;
    let escaped = HOSTED.replacen(
        rule,
        &format!(r#"{rule},"\u0061dmit":{{"anyone":true}}"#),
        1,
    );
    assert_eq!(repeated(&escaped).0, "oidc.admit");
}

#[test]
fn an_admit_rule_that_holds_a_reach_key_is_refused_naming_reach_and_one_without_it_loads() {
    let site = r#"{"hosted":{"origin":"https://flare.example.com","listen":"127.0.0.1:8080","creators":"anyone admitted","stores":{"region":"eu-west-1","table":"flare-shares","bucket":"flare-files"}},"oidc":{"issuer":"https://accounts.google.com","client_id":"abc","client_secret_file":"/run/secrets/google","admit":RULE}}"#;
    for (without, with) in [
        (
            r#"{"domain":"example.com"}"#,
            r#"{"domain":"example.com","reach":"everything"}"#,
        ),
        (
            r#"{"anyone":true}"#,
            r#"{"anyone":true,"reach":"everything"}"#,
        ),
        (
            r#"{"emails":[{"email":"a@example.com","principal":"google:a"}]}"#,
            r#"{"emails":[{"email":"a@example.com","principal":"google:a","reach":"everything"}]}"#,
        ),
    ] {
        let loaded = parse(&site.replace("RULE", without));
        assert!(loaded.is_ok(), "{without}: {:?}", loaded.err());
        let refused = parse(&site.replace("RULE", with)).expect_err(with);
        assert!(matches!(refused, Problem::Shape(_)), "{with}: {refused}");
        assert!(refused.to_string().contains("reach"), "{with}: {refused}");
    }
}

#[test]
fn an_admit_rule_with_two_rules_or_none_is_refused_naming_oidc_admit_and_one_rule_loads() {
    let site = hosted_with(r#""creators":"anyone admitted""#).replacen(
        r#"{"domain":"example.com"}"#,
        "RULE",
        1,
    );
    assert!(site.contains("RULE"));
    for rule in [r#"{"domain":"example.com","anyone":true}"#, "{}"] {
        let message = invalid(&site.replace("RULE", rule));
        assert!(
            message.contains("oidc.admit must hold exactly one"),
            "{rule}: {message}"
        );
    }
    assert!(parse(&site.replace("RULE", r#"{"anyone":true}"#)).is_ok());
}

mod admit_guards;
mod list_in_place;
mod refusal_text;
mod variants;
