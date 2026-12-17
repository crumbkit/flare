use super::{checked, given, holds_more_than_an_origin, login_arg, login_server, version_line};
use crate::cli::{Cli, Verb};
use crate::codes::Failed;
use crate::codes::sign_in::sign_in_or_built_in;
use clap::{CommandFactory as _, FromArgMatches as _};
use crumbkit::{Call, Failure as _, Recovery};

const ACME: &str = "https://flare.acme.example";

/// flare's command as a build with `built_in` has it.
fn flare(built_in: Option<&str>) -> clap::Command {
    Cli::command().mut_subcommand("login", |login| {
        login.mut_args(|arg| login_arg(arg, built_in))
    })
}

/// The server that `flare login` with `args` parses in a build with
/// `built_in`.
fn parsed(args: &[&str], built_in: Option<&str>) -> Result<Option<String>, clap::Error> {
    let words = ["flare", "login"].iter().chain(args);
    let matches = flare(built_in).try_get_matches_from(words)?;
    match Cli::from_arg_matches(&matches)?.command {
        Verb::Login(args) => Ok(args.server),
        other => panic!("{other:?}"),
    }
}

/// The message of the refusal of `flare login` in a build with `built_in`.
fn refusal(given: Option<&str>, built_in: &str) -> Failed {
    login_server(given, Some(built_in)).unwrap_err()
}

#[test]
fn a_stock_build_prints_the_plain_version_line() {
    assert_eq!(version_line(None), env!("CARGO_PKG_VERSION"));
}

#[test]
fn a_custom_build_names_its_default_server_in_the_version_line() {
    assert_eq!(
        version_line(Some(ACME)),
        format!(
            "{}, built with default server https://flare.acme.example",
            env!("CARGO_PKG_VERSION")
        )
    );
}

#[test]
fn login_help_in_a_custom_build_names_its_default_server() {
    let help = |built_in| {
        let mut flare = flare(built_in);
        let login = flare.find_subcommand_mut("login").unwrap();
        login.render_long_help().to_string()
    };
    let custom = help(Some(ACME));
    assert!(
        custom.contains("The flare server, such as https://flare.example.org. Without one, flare uses https://flare.acme.example, the server this flare was built with."),
        "{custom}"
    );
    assert!(custom.contains("[SERVER]"), "{custom}");
    let stock = help(None);
    assert!(
        stock.contains("The flare server, such as https://flare.example.org\n"),
        "{stock}"
    );
    assert!(stock.contains("<SERVER>"), "{stock}");
}

#[test]
fn login_uses_the_named_server_over_the_built_in_one() {
    let named = parsed(&["https://flare.example.org"], Some(ACME)).unwrap();
    assert_eq!(
        login_server(named.as_deref(), Some(ACME)).unwrap().as_str(),
        "https://flare.example.org"
    );
}

#[test]
fn login_uses_the_built_in_server_when_none_is_named() {
    let named = parsed(&[], Some(ACME)).unwrap();
    assert_eq!(named, None);
    assert_eq!(login_server(None, Some(ACME)).unwrap().as_str(), ACME);
}

#[test]
fn a_stock_build_still_requires_a_server_for_login() {
    let refused = parsed(&[], None).unwrap_err();
    assert_eq!(
        refused.kind(),
        clap::error::ErrorKind::MissingRequiredArgument
    );
    assert_eq!(parsed(&[ACME], None).unwrap().as_deref(), Some(ACME));
}

#[test]
fn a_variable_set_to_nothing_gives_a_stock_build() {
    assert_eq!(given(Some("")), None);
    assert_eq!(given(None), None);
    assert_eq!(given(Some(ACME)), Some(ACME));
}

/// Checks that a build with `value` refuses `flare login` with `reason`,
/// names the build and prints the value as `shown`, and that a server a
/// person names still works in it.
fn assert_refused_naming_the_build(value: &str, shown: &str, reason: &str) {
    let refused = refusal(None, value);
    assert_eq!(refused.code().as_str(), "flare::login::invalid_server");
    assert_eq!(
        refused.to_string(),
        format!(
            "{shown} is not a flare server's origin: {reason}; this address was built into flare with FLARE_BUILD_DEFAULT_SERVER, so name a server yourself: flare login <SERVER>"
        )
    );
    assert_eq!(
        login_server(Some(ACME), Some(value)).unwrap().as_str(),
        ACME
    );
}

#[test]
fn a_built_in_value_that_is_not_a_url_is_refused_naming_the_build() {
    assert_refused_naming_the_build("flare.acme.example", "the address", "it is not a URL");
}

#[test]
fn a_built_in_value_that_is_not_https_is_refused_naming_the_build() {
    assert_refused_naming_the_build(
        "http://flare.acme.example",
        "http://flare.acme.example",
        "flare sends its token only over https",
    );
}

#[test]
fn a_built_in_value_with_a_user_name_or_password_is_refused_without_printing_them() {
    for value in [
        "https://user@flare.acme.example",
        "https://:pass@flare.acme.example",
    ] {
        assert_refused_naming_the_build(value, ACME, "it holds a user name or password");
    }
}

#[test]
fn a_built_in_value_with_a_path_a_query_or_a_fragment_is_refused_without_printing_them() {
    for value in [
        "https://flare.acme.example/path",
        "https://flare.acme.example?query",
        "https://flare.acme.example#fragment",
    ] {
        assert_refused_naming_the_build(value, ACME, "it holds a path, a query or a fragment");
    }
}

#[test]
fn a_named_server_that_is_not_an_origin_is_refused_without_naming_the_build() {
    let refused = refusal(Some("flare.example.org"), ACME).to_string();
    assert_eq!(
        refused,
        "the address is not a flare server's origin: it is not a URL"
    );
}

#[test]
fn a_built_in_value_with_a_secret_or_a_control_character_prints_only_its_scheme_and_host() {
    let value = "https://flare.acme.example/key\u{1b}[2J\u{202e}?secret=1";
    let mut flare = flare(Some(value));
    let login = flare.find_subcommand_mut("login").unwrap();
    for text in [
        version_line(Some(value)),
        login.render_help().to_string(),
        refusal(None, value).to_string(),
    ] {
        assert!(
            !text.contains(['\u{1b}', '\u{202e}'])
                && !text.contains("key")
                && !text.contains("secret")
                && text.contains(ACME),
            "{text:?}"
        );
    }
}

#[test]
fn no_saved_login_in_a_custom_build_recovers_with_login_to_the_built_in_server() {
    assert_eq!(
        sign_in_or_built_in(None, Some(ACME)),
        Recovery::Terminal(Call::new(&["login"]).value("server", ACME))
    );
    let saved = "https://flare.example.org";
    assert_eq!(
        sign_in_or_built_in(Some(saved), Some(ACME)),
        Recovery::Terminal(Call::new(&["login"]).value("server", saved))
    );
}

#[test]
fn no_saved_login_in_a_stock_build_keeps_the_hint() {
    let hint = Recovery::hint(
        "a person runs flare login with their flare server's address, such as https://flare.example.org, in a terminal",
    );
    assert_eq!(sign_in_or_built_in(None, None), hint);
    assert_eq!(sign_in_or_built_in(None, Some("not an origin")), hint);
}

#[test]
fn a_built_in_value_that_holds_more_than_an_origin_fails_the_build() {
    for value in [
        "https://user:pass@flare.acme.example",
        "https://user@flare.acme.example",
        "https:user:pass@flare.acme.example",
        "https://flare.acme.example/key",
        "https://flare.acme.example?key=1",
        "https://flare.acme.example/?key=1",
        "https://flare.acme.example#key",
        "https://flare.acme.example\\key",
        "https:flare.acme.example/key",
        "https:/flare.acme.example/key",
        "https:flare.acme.example",
        "flare.acme.example",
        "HTTPS://flare.acme.example",
        "ftp://flare.acme.example",
    ] {
        assert!(holds_more_than_an_origin(Some(value)), "{value}");
        let refused = std::panic::catch_unwind(|| checked(Some(value)));
        assert!(refused.is_err(), "{value}");
    }
    for value in [
        ACME,
        "https://flare.acme.example/",
        "https://flare.acme.example:8443",
        "http://127.0.0.1:4000",
    ] {
        assert!(!holds_more_than_an_origin(Some(value)), "{value}");
        assert_eq!(checked(Some(value)), Some(value));
    }
    assert_eq!(checked(None), None);
}
