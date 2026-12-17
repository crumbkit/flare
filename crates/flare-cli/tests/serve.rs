//! `flare serve` serves only a hosted site. It refuses a config without a
//! hosted section, the flags and commands of the removed local site, and a
//! bad hosted config, each before it binds.
#![cfg(test)]

#[path = "../../flare-auth-loopback/tests/support/scratch.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::new_without_default,
    reason = "the scratch directory is flare-auth-loopback's test support, and these tests use part of it"
)]
pub mod loopback_scratch;
#[path = "support/run.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::new_without_default,
    reason = "the run helper is test support, and each test file uses part of it"
)]
pub mod run;

use run::{Home, Ran};
use std::os::unix::fs::PermissionsExt as _;

/// The end of the refusal of a config without a `hosted` section.
const NO_HOSTED: &str = "flare serve has nothing to serve: flare serve runs only a hosted site";

/// The entries under `<state>/flare/` that are not the usage log, which
/// every command writes.
fn state_written(home: &Home) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(home.state().join("flare")) else {
        return Vec::new();
    };
    entries
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with("usage."))
        .collect()
}

#[test]
fn serve_refuses_a_config_without_a_hosted_section() {
    let home = Home::new();
    let client =
        r#"{"client":{"server":"https://flare.example.com","token_command":["/bin/echo"]}}"#;
    home.write_config(client);
    let ran = home.run(&["serve"]);
    ran.assert_failed("flare::config::invalid");
    assert!(
        ran.all().contains(&format!(
            "config.json has no hosted section, so {NO_HOSTED}"
        )),
        "{}",
        ran.all()
    );
    assert!(
        !ran.all().contains("is not a flare config"),
        "{}",
        ran.all()
    );
    assert_eq!(state_written(&home), Vec::<String>::new());
}

#[test]
fn serve_without_a_config_file_says_the_default_file_could_not_be_read() {
    let home = Home::new();
    let ran = home.run(&["serve"]);
    ran.assert_failed("flare::config::unreadable");
    assert!(
        ran.all()
            .contains("config.json could not be read: No such file or directory"),
        "{}",
        ran.all()
    );
    assert!(
        !ran.all().contains("is not a flare config"),
        "{}",
        ran.all()
    );
    assert_eq!(state_written(&home), Vec::<String>::new());
}

#[test]
fn flare_serve_takes_no_board_or_launch_flags() {
    let home = Home::new();
    for (flag, value) in [
        ("--board", "/nonexistent"),
        ("--board-program", "/nonexistent"),
        ("--port", "8080"),
        ("--idle-exit", "1h"),
    ] {
        let ran = home.run(&["serve", flag, value]);
        assert_eq!(ran.code, Some(2), "{flag}: {}", ran.all());
        assert!(
            ran.all().contains(&format!("unexpected argument '{flag}'")),
            "{flag}: {}",
            ran.all()
        );
    }
    for verb in ["publish", "bind", "open"] {
        let ran = home.run(&[verb]);
        assert_eq!(ran.code, Some(2), "{verb}: {}", ran.all());
        assert!(
            ran.all()
                .contains(&format!("unrecognized subcommand '{verb}'")),
            "{verb}: {}",
            ran.all()
        );
    }
}

#[test]
fn serve_refuses_a_config_with_an_unknown_key_or_a_client_secret() {
    let home = Home::new();
    let secret = home.path().join("client_secret");
    let whole = hosted_config(secret.to_str().unwrap(), "https://127.0.0.1:1");
    home.write_config(&whole.replacen('{', r#"{"colour":"blue","#, 1));
    home.run(&["serve"]).assert_failed("flare::config::invalid");
    home.write_config(&whole.replace(
        r#""client_id":"x","#,
        r#""client_id":"x","client_secret":"not-here","#,
    ));
    let ran = home.run(&["serve"]);
    ran.assert_failed("flare::config::invalid");
    assert!(
        ran.all().contains(
            "it holds a client_secret key; remove it and keep the secret in the file that oidc.client_secret_file names"
        ),
        "{}",
        ran.all()
    );
    assert!(!ran.all().contains("flare-oidc-google"), "{}", ran.all());
    assert!(!ran.all().contains("not-here"), "{}", ran.all());
    home.write_config("{ not json");
    home.run(&["serve"]).assert_failed("flare::config::invalid");
    let directory = home.path().join("home");
    home.run(&["serve", "--config", directory.to_str().unwrap()])
        .assert_failed("flare::config::unreadable");
}

/// The stores of every hosted config here. Each run that starts a hosted
/// site points both AWS endpoints at a closed port, so no request reaches
/// AWS.
const STORES: &str =
    r#""stores":{"region":"eu-west-1","table":"flare-shares","bucket":"flare-files"}"#;

/// A port on 127.0.0.1 that nothing listens on.
fn closed_port() -> u16 {
    std::net::TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// Runs `flare serve` with `home`'s config, in `home`, which holds no
/// board, with both AWS endpoints at a closed port on 127.0.0.1 and made-up
/// keys, so a store request fails with `flare::stores::unavailable` and
/// never reaches AWS.
fn serve_hosted(home: &Home) -> Ran {
    let closed = format!("http://127.0.0.1:{}", closed_port());
    #[expect(clippy::disallowed_methods, reason = "the tests run the built binary")]
    let output = home
        .command(&["serve"])
        .current_dir(home.path())
        .env("AWS_ENDPOINT_URL_DYNAMODB", &closed)
        .env("AWS_ENDPOINT_URL_S3", &closed)
        .env("AWS_ACCESS_KEY_ID", "made-up-key-id")
        .env("AWS_SECRET_ACCESS_KEY", "made-up-secret-key")
        .output()
        .unwrap();
    Ran::from(output)
}

/// A hosted config with stores whose secret file is `secret` and whose
/// issuer is `issuer`.
fn hosted_config(secret: &str, issuer: &str) -> String {
    format!(
        r#"{{"hosted":{{"origin":"https://flare.example.com","listen":"127.0.0.1:0",{STORES}}},"oidc":{{"issuer":"{issuer}","client_id":"x","client_secret_file":"{secret}","admit":{{"domain":"example.com","reach":"everything"}}}}}}"#
    )
}

#[test]
fn serve_refuses_a_hosted_config_without_its_keys_naming_each_and_admits_a_whole_one() {
    let home = Home::new();
    let secret = home.path().join("client_secret");
    run::write(&secret, "made-up-secret");
    let whole = hosted_config(secret.to_str().unwrap(), "https://127.0.0.1:1");
    for (broken, key) in [
        (
            whole.replace("https://flare.example.com", "http://flare.example.com"),
            "hosted.origin",
        ),
        (
            whole.replace("https://flare.example.com", "https://flare.example.com/x"),
            "hosted.origin",
        ),
        (
            whole.replace(
                &format!(r#""client_secret_file":"{}","#, secret.display()),
                "",
            ),
            "oidc.client_secret_file",
        ),
        (
            whole.replace(secret.to_str().unwrap(), "client_secret"),
            "oidc.client_secret_file",
        ),
        (
            r#"{"hosted":{"origin":"https://flare.example.com","listen":"127.0.0.1:0"}}"#
                .to_owned(),
            "oidc",
        ),
    ] {
        home.write_config(&broken);
        let ran = serve_hosted(&home);
        ran.assert_failed("flare::config::invalid");
        assert!(ran.all().contains(key), "{key}: {}", ran.all());
    }
    // The whole config passes the config and secret checks and stops at the
    // provider, which nothing serves, before it checks the stores.
    home.write_config(&whole);
    serve_hosted(&home).assert_failed("flare::oidc::provider_unavailable");
}

#[test]
fn serve_refuses_a_hosted_secret_file_that_is_missing_or_writable_by_others_naming_the_path() {
    use std::os::unix::fs::PermissionsExt as _;
    let home = Home::new();
    let secret = home.path().join("client_secret");
    home.write_config(&hosted_config(
        secret.to_str().unwrap(),
        "https://127.0.0.1:1",
    ));
    let missing = serve_hosted(&home);
    missing.assert_failed("flare::oidc::secret_unavailable");
    assert!(
        missing.all().contains(secret.to_str().unwrap()),
        "{}",
        missing.all()
    );
    run::write(&secret, "made-up-secret");
    std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o666)).unwrap();
    let writable = serve_hosted(&home);
    writable.assert_failed("flare::oidc::secret_unavailable");
    assert!(writable.all().contains("writable"), "{}", writable.all());
    assert!(
        !writable.all().contains("made-up-secret"),
        "{}",
        writable.all()
    );
    std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o600)).unwrap();
    serve_hosted(&home).assert_failed("flare::oidc::provider_unavailable");
}

#[test]
fn a_hosted_site_reads_its_client_secret_before_it_reaches_its_stores() {
    let home = Home::new();
    let secret = home.path().join("client_secret");
    run::write(&secret, "made-up-secret");
    std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o000)).unwrap();
    home.write_config(&hosted_config(
        secret.to_str().unwrap(),
        "https://127.0.0.1:1",
    ));
    let ran = serve_hosted(&home);
    std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o600)).unwrap();
    ran.assert_failed("flare::oidc::secret_unavailable");
    assert!(!ran.all().contains("made-up-secret"), "{}", ran.all());
}

/// A hosted config that signs people in through a proxy whose key set is
/// at `jwks_url`.
fn proxy_config(jwks_url: &str) -> String {
    format!(
        r#"{{"hosted":{{"origin":"https://flare.example.com","listen":"127.0.0.1:0",{STORES}}},"proxy":{{"issuer":"https://sso.example.com","audience":"flare","jwks_url":"{jwks_url}","cookie":"proxy_token","algorithms":["RS256"],"admit":{{"domain":"example.com","reach":"everything"}}}}}}"#
    )
}

#[test]
fn serve_refuses_a_proxy_key_set_it_cannot_fetch_before_binding_and_admits_a_whole_proxy_config() {
    let home = Home::new();
    let whole = proxy_config("https://127.0.0.1:1/jwks");
    for (broken, key) in [
        (
            whole.replace("https://127.0.0.1:1/jwks", "http://127.0.0.1:1/jwks"),
            "proxy.jwks_url",
        ),
        (
            whole.replace(r#""RS256""#, r#""HS256""#),
            "proxy.algorithms",
        ),
        (whole.replace(r#""cookie":"proxy_token","#, ""), "cookie"),
    ] {
        home.write_config(&broken);
        let ran = serve_hosted(&home);
        ran.assert_failed("flare::config::invalid");
        assert!(ran.all().contains(key), "{key}: {}", ran.all());
    }
    // The whole config passes the config checks and stops at the key set,
    // which nothing serves, before it checks the stores and binds the
    // listen address.
    home.write_config(&whole);
    let ran = serve_hosted(&home);
    ran.assert_failed("flare::proxy::keys_unavailable");
    assert!(ran.all().contains("proxy.jwks_url"), "{}", ran.all());
    assert!(
        ran.all().contains("https://127.0.0.1:1/jwks"),
        "{}",
        ran.all()
    );
}
