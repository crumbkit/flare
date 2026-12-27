//! `flare people sign-out`: it reads the stores from the same config as
//! `flare serve`, refuses a person of the other identity kind before it
//! asks or reads a store, refuses a table that names people by the other
//! kind before it ends anything, stops with a retry when a store does not
//! answer, and prints only its counts. With `--yes` no outcome names the
//! person. What it ends and revokes is flare-core's
//! `sign_out`, whose own tests and flare-server's `sign_out` tests run it
//! on the stores a site serves from.
//!
//! These tests sign nobody in, so they run on every system.
use crate::run::{Home, Ran, write};
use crate::stand_in::{
    ACCESS_KEY_ID, SECRET_ACCESS_KEY, create_bucket, create_table, dynamodb_client, random_name,
    stand_in_url,
};
use aws_sdk_dynamodb::types::AttributeValue;
use serde_json::{Value, json};
use std::collections::HashMap;
use tokio::runtime::Runtime;

/// An address that no test signs in.
const ANA: &str = "ana@content.example";

/// A username that no test signs in, which no other output text holds.
const ANAK: &str = "anakwe";

/// Asserts that neither standard output nor standard error of `ran` holds
/// the person's address or username.
fn assert_names_no_one(ran: &Ran) {
    for name in [ANA, ANAK] {
        assert!(
            !ran.all().contains(name),
            "the output names {name}: {}",
            ran.all()
        );
    }
}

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
    let ran = sign_out(&home, ANAK, (SILENT, SILENT));
    ran.assert_failed("flare::people::invalid_person");
    assert!(
        !ran.all().contains("flare::stores::unavailable"),
        "{}",
        ran.all()
    );
    assert_names_no_one(&ran);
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
    assert_names_no_one(&ran);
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
        json!({"sessions_ended": 0, "signed_in_during": false, "tokens_revoked": 0}),
        "{printed}"
    );
    assert_names_no_one(&ran);
    assert!(ran.stderr.contains("Waiting 61 seconds"), "{}", ran.stderr);
    // The table had no identity marker and held nothing, and the sign-out
    // read it without writing one.
    assert_eq!(runtime.block_on(items(&table)), Vec::<String>::new());
}

/// Every item of `table`, each written as its sorted attributes.
async fn items(table: &str) -> Vec<String> {
    let scanned = dynamodb_client()
        .scan()
        .table_name(table)
        .consistent_read(true)
        .send()
        .await
        .unwrap();
    let mut items: Vec<String> = scanned
        .items()
        .iter()
        .map(|item| {
            let mut attributes: Vec<_> = item.iter().collect();
            attributes.sort_by_key(|(name, _)| name.as_str());
            format!("{attributes:?}")
        })
        .collect();
    items.sort();
    items
}

/// Puts an item with the text attributes `attributes` into `table`.
async fn put(table: &str, attributes: &[(&str, &str)]) {
    let item: HashMap<String, AttributeValue> = attributes
        .iter()
        .map(|(name, value)| ((*name).to_owned(), AttributeValue::S((*value).to_owned())))
        .collect();
    dynamodb_client()
        .put_item()
        .table_name(table)
        .set_item(Some(item))
        .send()
        .await
        .unwrap();
}

#[test]
fn flare_people_sign_out_refuses_a_table_that_names_people_by_username_and_leaves_its_sessions_and_tokens()
 {
    let runtime = Runtime::new().unwrap();
    let (table, bucket) = (random_name("flare-signout"), random_name("flare-signout"));
    // A token id is 32 hexadecimal digits.
    let token = &"0f".repeat(16);
    let session = format!("SESS#{}", "ab".repeat(32));
    let before = runtime.block_on(async {
        create_table(&table, None).await;
        create_bucket(&bucket).await;
        put(
            &table,
            &[("pk", "IDENTITY"), ("sk", "IDENTITY"), ("kind", "username")],
        )
        .await;
        put(
            &table,
            &[
                ("pk", &session),
                ("sk", "SESS"),
                ("email", ANA),
                ("person", ANAK),
            ],
        )
        .await;
        put(
            &table,
            &[
                ("pk", &format!("TOKEN#{token}")),
                ("sk", "TOKEN"),
                ("owner", ANAK),
            ],
        )
        .await;
        put(
            &table,
            &[
                ("pk", &format!("LABELS#{ANAK}")),
                ("sk", "L#laptop"),
                ("token", token),
            ],
        )
        .await;
        items(&table).await
    });
    let (dynamodb, s3) = (
        stand_in_url("FLARE_TEST_DYNAMODB"),
        stand_in_url("FLARE_TEST_S3"),
    );

    let ran = sign_out(&hosted(&table, &bucket), ANA, (&dynamodb, &s3));

    ran.assert_failed("flare::config::identity_changed");
    assert!(!ran.stderr.contains("Waiting"), "{}", ran.stderr);
    assert_names_no_one(&ran);
    assert_eq!(runtime.block_on(items(&table)), before);
}
