//! `flare people sign-out`: it reads the stores from the same config as
//! `flare serve`, refuses a person of the other identity kind before it
//! asks or reads a store, stops with a retry when a store does not answer, and
//! prints only two counts. What it ends and revokes is flare-core's
//! `sign_out`, whose own tests and flare-server's `sign_out` tests run it
//! on the stores a site serves from.
//!
//! These tests sign nobody in, so they run on every system.
use crate::run::{Home, Ran, write};
use crate::stand_in::{
    ACCESS_KEY_ID, SECRET_ACCESS_KEY, create_bucket, create_table, random_name, stand_in_url,
};
use serde_json::{Value, json};
use tokio::runtime::Runtime;

/// An address that no test signs in.
const ANA: &str = "ana@content.example";

/// A home whose config names `table` and `bucket` as the hosted stores, on
/// a site that names people by address.
fn hosted(table: &str, bucket: &str) -> Home {
    let home = Home::new();
    let secret = home.path().join("client_secret");
    write(&secret, "secret");
    home.write_config(&format!(
        r#"{{"hosted":{{"origin":"https://flare.content.example","listen":"127.0.0.1:8080","stores":{{"region":"us-east-1","table":"{table}","bucket":"{bucket}"}}}},"oidc":{{"issuer":"https://issuer.content.example","client_id":"flare","client_secret_file":"{secret}","admit":{{"domain":"content.example"}}}}}}"#,
        secret = secret.display(),
    ));
    home
}

/// Runs `flare people sign-out <person> --yes --json` with `dynamodb` and
/// `s3` as the AWS endpoints, which the shipped `Stores::connect` reads
/// from the environment.
fn sign_out(home: &Home, person: &str, (dynamodb, s3): (&str, &str)) -> Ran {
    #[expect(clippy::disallowed_methods, reason = "the tests run the built binary")]
    let output = home
        .command(&["people", "sign-out", person, "--yes", "--json"])
        .env("AWS_ENDPOINT_URL_DYNAMODB", dynamodb)
        .env("AWS_ENDPOINT_URL_S3", s3)
        .env("AWS_ACCESS_KEY_ID", ACCESS_KEY_ID)
        .env("AWS_SECRET_ACCESS_KEY", SECRET_ACCESS_KEY)
        .env("AWS_MAX_ATTEMPTS", "1")
        .output()
        .unwrap();
    Ran::from(output)
}

/// An endpoint where nothing listens, so every store call fails.
const SILENT: &str = "http://127.0.0.1:9";

#[test]
fn flare_people_sign_out_refuses_a_username_on_a_site_that_names_people_by_address_before_it_reads_a_store()
 {
    let home = hosted("flare-unread", "flare-unread");
    let ran = sign_out(&home, "ana", (SILENT, SILENT));
    ran.assert_failed("flare::people::invalid_person");
    assert!(
        !ran.all().contains("flare::stores::unavailable"),
        "{}",
        ran.all()
    );
}

#[test]
fn flare_people_sign_out_takes_an_address_on_that_site_and_stops_with_a_retry_when_the_stores_do_not_answer()
 {
    let home = hosted("flare-unread", "flare-unread");
    let ran = sign_out(&home, ANA, (SILENT, SILENT));
    ran.assert_failed("flare::stores::unavailable");
    let printed: Value = serde_json::from_str(ran.stdout.trim()).unwrap();
    assert_eq!(
        printed["recovery"],
        json!({"kind": "retry"}),
        "{}",
        ran.all()
    );
    assert!(!ran.all().contains(ANA), "the failure names the person");
}

#[test]
fn flare_people_sign_out_refuses_a_config_that_names_no_hosted_stores() {
    let home = Home::new();
    home.write_config("{}");
    sign_out(&home, ANA, (SILENT, SILENT)).assert_failed("flare::config::invalid");
}

#[test]
fn flare_people_sign_out_waits_61_seconds_and_prints_only_its_two_counts() {
    let runtime = Runtime::new().unwrap();
    let (table, bucket) = (random_name("flare-signout"), random_name("flare-signout"));
    runtime.block_on(async {
        create_table(&table, None).await;
        create_bucket(&bucket).await;
    });
    let (dynamodb, s3) = (
        stand_in_url("FLARE_TEST_DYNAMODB"),
        stand_in_url("FLARE_TEST_S3"),
    );

    let ran = sign_out(&hosted(&table, &bucket), ANA, (&dynamodb, &s3));

    ran.assert_ok();
    let printed: Value = serde_json::from_str(ran.stdout.trim()).unwrap();
    assert_eq!(
        printed["data"],
        json!({"sessions_ended": 0, "tokens_revoked": 0}),
        "{printed}"
    );
    assert!(!ran.stdout.contains(ANA), "the document names the person");
    assert!(ran.stderr.contains("Waiting 61 seconds"), "{}", ran.stderr);
}
