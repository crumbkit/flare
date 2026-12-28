//! `flare delete --config` against DynamoDB Local and SeaweedFS stand-ins:
//! the site's operator deletes a share on the stores that the config
//! names, with no server, and a share that does not exist is refused
//! before anything is written. What the delete removes is flare-core's
//! `finish_delete`, whose contract suite runs on these stand-ins too.
//!
//! These tests sign nobody in, so they run on every system.
use crate::run::{Home, Ran, write};
use crate::stand_in::{
    ACCESS_KEY_ID, SECRET_ACCESS_KEY, create_bucket, create_table, dynamodb_client, random_name,
    s3_client, stand_in_url,
};
use aws_sdk_dynamodb::types::AttributeValue;
use serde_json::{Value, json};
use std::collections::HashMap;
use tokio::runtime::Runtime;

/// The share these tests store.
const SHARE: &str = "7f3c09b1d4e2a8c6f5b7e0d1c2a3e1a9";
/// A second share, which a delete of [`SHARE`] leaves as it was.
const OTHER: &str = "0a1b2c3d4e5f60718293a4b5c6d7e8f9";

/// A home whose config names `table` and `bucket` as the hosted stores.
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

/// Runs `flare delete <share> --config <config> --yes --json` with the
/// stand-ins as the AWS endpoints.
fn delete(home: &Home, share: &str) -> Ran {
    let config = home.config().join("flare").join("config.json");
    let output = home
        .command(&[
            "delete",
            share,
            "--config",
            config.to_str().unwrap(),
            "--yes",
            "--json",
        ])
        .env(
            "AWS_ENDPOINT_URL_DYNAMODB",
            stand_in_url("FLARE_TEST_DYNAMODB"),
        )
        .env("AWS_ENDPOINT_URL_S3", stand_in_url("FLARE_TEST_S3"))
        .env("AWS_ACCESS_KEY_ID", ACCESS_KEY_ID)
        .env("AWS_SECRET_ACCESS_KEY", SECRET_ACCESS_KEY)
        .output()
        .unwrap();
    Ran::from(output)
}

/// Stores the own item of `share`, as a create writes it, and one file
/// under it in the bucket.
async fn store_share(table: &str, bucket: &str, share: &str) {
    let text = |value: &str| AttributeValue::S(value.to_owned());
    let number = |value: u64| AttributeValue::N(value.to_string());
    let item = HashMap::from([
        ("pk".to_owned(), text(&format!("SHARE#{share}"))),
        ("sk".to_owned(), text("META")),
        ("owner".to_owned(), text("ana@content.example")),
        ("kind".to_owned(), text("document")),
        ("title".to_owned(), text("Budget review")),
        ("created".to_owned(), number(1_795_424_400)),
        ("latest".to_owned(), number(1)),
    ]);
    dynamodb_client()
        .put_item()
        .table_name(table)
        .set_item(Some(item))
        .send()
        .await
        .unwrap();
    s3_client()
        .put_object()
        .bucket(bucket)
        .key(format!("files/{share}/fedcba9876543210fedcba9876543210"))
        .content_type("image/png")
        .body(b"PNG".to_vec().into())
        .send()
        .await
        .unwrap();
}

/// Whether any item of `table`, and any object of `bucket`, names `share`.
async fn what_names(table: &str, bucket: &str, share: &str) -> (bool, bool) {
    let scanned = dynamodb_client()
        .scan()
        .table_name(table)
        .send()
        .await
        .unwrap();
    let in_table = scanned
        .items()
        .iter()
        .any(|item| format!("{item:?}").contains(share));
    let listed = s3_client()
        .list_objects_v2()
        .bucket(bucket)
        .send()
        .await
        .unwrap();
    let in_bucket = listed
        .contents()
        .iter()
        .any(|object| object.key().is_some_and(|key| key.contains(share)));
    (in_table, in_bucket)
}

#[test]
fn the_operator_deletes_a_share_on_the_stores_with_no_server() {
    let runtime = Runtime::new().unwrap();
    let (table, bucket) = (random_name("flare-delete"), random_name("flare-delete"));
    runtime.block_on(async {
        create_table(&table, None).await;
        create_bucket(&bucket).await;
        store_share(&table, &bucket, SHARE).await;
        store_share(&table, &bucket, OTHER).await;
    });

    let ran = delete(&hosted(&table, &bucket), SHARE);

    ran.assert_ok();
    let printed: Value = serde_json::from_str(ran.stdout.trim()).unwrap();
    assert_eq!(printed["data"]["id"], json!(SHARE), "{printed}");
    assert_eq!(printed["data"]["finished"], json!(true), "{printed}");
    assert_eq!(printed["data"]["files_deleted"], json!(1), "{printed}");
    assert!(
        !ran.all().contains("Budget review") && !ran.all().contains("ana@content.example"),
        "{}",
        ran.all()
    );
    let names = |share| runtime.block_on(what_names(&table, &bucket, share));
    assert_eq!(names(SHARE), (false, false));
    assert_eq!(names(OTHER), (true, true));
}

#[test]
fn the_operator_is_refused_for_a_share_that_does_not_exist_and_nothing_is_written() {
    let runtime = Runtime::new().unwrap();
    let (table, bucket) = (random_name("flare-delete"), random_name("flare-delete"));
    runtime.block_on(async {
        create_table(&table, None).await;
        create_bucket(&bucket).await;
    });

    delete(&hosted(&table, &bucket), SHARE).assert_failed("flare::shares::not_found");

    let scanned = runtime
        .block_on(dynamodb_client().scan().table_name(&table).send())
        .unwrap();
    assert_eq!(scanned.count(), 0);
}

#[test]
fn the_operator_is_refused_for_a_config_that_names_no_hosted_stores() {
    let home = Home::new();
    home.write_config("{}");
    delete(&home, SHARE).assert_failed("flare::config::invalid");
}
