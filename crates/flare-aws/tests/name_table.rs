//! The input table of the hosted config's three names: each row gives the
//! input and either acceptance or the exact refusal text, through
//! `TryFrom<&str>` and through the config's serde reader.
#![cfg(test)]

use flare_aws::{BucketName, ConfigError, HostedConfig, Region, TableName};
use serde_json::json;

/// Which name of the config a table's rows go in.
#[derive(Clone, Copy)]
enum Key {
    Region,
    Table,
    Bucket,
}

/// Reads a config whose `key` holds `input` and whose other two names are
/// valid, and gives back the text of the name at `key`.
fn through_serde(key: Key, input: &str) -> Result<String, String> {
    let (region, table, bucket) = match key {
        Key::Region => (input, "flare-shares", "flare-files"),
        Key::Table => ("eu-west-1", input, "flare-files"),
        Key::Bucket => ("eu-west-1", "flare-shares", input),
    };
    let config = json!({"region": region, "table": table, "bucket": bucket});
    let parsed =
        serde_json::from_value::<HostedConfig>(config).map_err(|error| error.to_string())?;
    Ok(match key {
        Key::Region => parsed.region().as_str(),
        Key::Table => parsed.table().as_str(),
        Key::Bucket => parsed.bucket().as_str(),
    }
    .to_owned())
}

/// Checks each row through `TryFrom<&str>` and through the config's serde
/// reader, and that an accepted name gives back its text through `as_str`.
fn check<T>(key: Key, rows: Vec<(String, Option<&'static str>)>, as_str: fn(&T) -> &str)
where
    T: for<'a> TryFrom<&'a str, Error = ConfigError>,
{
    let name = std::any::type_name::<T>();
    for (input, refusal) in rows {
        let expected = refusal.map_or_else(|| Ok(input.clone()), |text| Err(text.to_owned()));
        let given = T::try_from(input.as_str())
            .map(|value| as_str(&value).to_owned())
            .map_err(|error| error.to_string());
        assert_eq!(given, expected, "{name} try_from {input:?}");
        assert_eq!(
            through_serde(key, &input),
            expected,
            "{name} serde {input:?}"
        );
    }
}

#[test]
fn a_region_gives_each_row_of_its_table() {
    check(Key::Region, region_rows(), Region::as_str);
}

#[test]
fn a_table_name_gives_each_row_of_its_table() {
    check(Key::Table, table_name_rows(), TableName::as_str);
}

#[test]
fn a_bucket_name_gives_each_row_of_its_table() {
    check(Key::Bucket, bucket_name_rows(), BucketName::as_str);
}

/// The refusal of a region that breaks its spelling rule.
const REGION_RULE: &str = "the hosted config's region must be 1 to 32 lower-case letters, digits and hyphens, starting and ending with a letter or digit";

/// The refusal of a table that breaks its spelling rule.
const TABLE_RULE: &str =
    "the hosted config's table must be 3 to 255 letters, digits, underscores, hyphens and dots";

/// The refusal of a bucket that breaks its spelling rule.
const BUCKET_RULE: &str = "the hosted config's bucket must be 3 to 63 lower-case letters, digits and hyphens, starting and ending with a letter or digit";

/// Every row of [`Region`]: the input, and `None` when it is accepted or
/// the refusal's text.
fn region_rows() -> Vec<(String, Option<&'static str>)> {
    vec![
        ("".to_owned(), Some(REGION_RULE)),
        ("r".repeat(32), None),
        ("r".repeat(33), Some(REGION_RULE)),
        ("a!b".to_owned(), Some(REGION_RULE)),
        ("a\"b".to_owned(), Some(REGION_RULE)),
        ("a#b".to_owned(), Some(REGION_RULE)),
        ("a$b".to_owned(), Some(REGION_RULE)),
        ("a%b".to_owned(), Some(REGION_RULE)),
        ("a&b".to_owned(), Some(REGION_RULE)),
        ("a'b".to_owned(), Some(REGION_RULE)),
        ("a(b".to_owned(), Some(REGION_RULE)),
        ("a)b".to_owned(), Some(REGION_RULE)),
        ("a*b".to_owned(), Some(REGION_RULE)),
        ("a+b".to_owned(), Some(REGION_RULE)),
        ("a,b".to_owned(), Some(REGION_RULE)),
        ("a-b".to_owned(), None),
        ("a.b".to_owned(), Some(REGION_RULE)),
        ("a/b".to_owned(), Some(REGION_RULE)),
        ("a:b".to_owned(), Some(REGION_RULE)),
        ("a;b".to_owned(), Some(REGION_RULE)),
        ("a<b".to_owned(), Some(REGION_RULE)),
        ("a=b".to_owned(), Some(REGION_RULE)),
        ("a>b".to_owned(), Some(REGION_RULE)),
        ("a?b".to_owned(), Some(REGION_RULE)),
        ("a@b".to_owned(), Some(REGION_RULE)),
        ("a[b".to_owned(), Some(REGION_RULE)),
        ("a\\b".to_owned(), Some(REGION_RULE)),
        ("a]b".to_owned(), Some(REGION_RULE)),
        ("a^b".to_owned(), Some(REGION_RULE)),
        ("a_b".to_owned(), Some(REGION_RULE)),
        ("a`b".to_owned(), Some(REGION_RULE)),
        ("a{b".to_owned(), Some(REGION_RULE)),
        ("a|b".to_owned(), Some(REGION_RULE)),
        ("a}b".to_owned(), Some(REGION_RULE)),
        ("a~b".to_owned(), Some(REGION_RULE)),
        ("Abc".to_owned(), Some(REGION_RULE)),
        ("ABC".to_owned(), Some(REGION_RULE)),
        ("\u{e9}".to_owned(), Some(REGION_RULE)),
        ("caf\u{e9}".to_owned(), Some(REGION_RULE)),
        ("\0".to_owned(), Some(REGION_RULE)),
        ("a\0b".to_owned(), Some(REGION_RULE)),
        ("-ab".to_owned(), Some(REGION_RULE)),
        ("..".to_owned(), Some(REGION_RULE)),
        ("../a".to_owned(), Some(REGION_RULE)),
        ("...".to_owned(), Some(REGION_RULE)),
    ]
}

/// Every row of [`TableName`]: the input, and `None` when it is accepted or
/// the refusal's text.
fn table_name_rows() -> Vec<(String, Option<&'static str>)> {
    vec![
        ("".to_owned(), Some(TABLE_RULE)),
        ("t".repeat(255), None),
        ("t".repeat(256), Some(TABLE_RULE)),
        ("a!b".to_owned(), Some(TABLE_RULE)),
        ("a\"b".to_owned(), Some(TABLE_RULE)),
        ("a#b".to_owned(), Some(TABLE_RULE)),
        ("a$b".to_owned(), Some(TABLE_RULE)),
        ("a%b".to_owned(), Some(TABLE_RULE)),
        ("a&b".to_owned(), Some(TABLE_RULE)),
        ("a'b".to_owned(), Some(TABLE_RULE)),
        ("a(b".to_owned(), Some(TABLE_RULE)),
        ("a)b".to_owned(), Some(TABLE_RULE)),
        ("a*b".to_owned(), Some(TABLE_RULE)),
        ("a+b".to_owned(), Some(TABLE_RULE)),
        ("a,b".to_owned(), Some(TABLE_RULE)),
        ("a-b".to_owned(), None),
        ("a.b".to_owned(), None),
        ("a/b".to_owned(), Some(TABLE_RULE)),
        ("a:b".to_owned(), Some(TABLE_RULE)),
        ("a;b".to_owned(), Some(TABLE_RULE)),
        ("a<b".to_owned(), Some(TABLE_RULE)),
        ("a=b".to_owned(), Some(TABLE_RULE)),
        ("a>b".to_owned(), Some(TABLE_RULE)),
        ("a?b".to_owned(), Some(TABLE_RULE)),
        ("a@b".to_owned(), Some(TABLE_RULE)),
        ("a[b".to_owned(), Some(TABLE_RULE)),
        ("a\\b".to_owned(), Some(TABLE_RULE)),
        ("a]b".to_owned(), Some(TABLE_RULE)),
        ("a^b".to_owned(), Some(TABLE_RULE)),
        ("a_b".to_owned(), None),
        ("a`b".to_owned(), Some(TABLE_RULE)),
        ("a{b".to_owned(), Some(TABLE_RULE)),
        ("a|b".to_owned(), Some(TABLE_RULE)),
        ("a}b".to_owned(), Some(TABLE_RULE)),
        ("a~b".to_owned(), Some(TABLE_RULE)),
        ("Abc".to_owned(), None),
        ("ABC".to_owned(), None),
        ("\u{e9}".to_owned(), Some(TABLE_RULE)),
        ("caf\u{e9}".to_owned(), Some(TABLE_RULE)),
        ("\0".to_owned(), Some(TABLE_RULE)),
        ("a\0b".to_owned(), Some(TABLE_RULE)),
        ("-ab".to_owned(), None),
        ("..".to_owned(), Some(TABLE_RULE)),
        ("../a".to_owned(), Some(TABLE_RULE)),
        ("...".to_owned(), None),
    ]
}

/// Every row of [`BucketName`]: the input, and `None` when it is accepted or
/// the refusal's text.
fn bucket_name_rows() -> Vec<(String, Option<&'static str>)> {
    vec![
        ("".to_owned(), Some(BUCKET_RULE)),
        ("b".repeat(63), None),
        ("b".repeat(64), Some(BUCKET_RULE)),
        ("a!b".to_owned(), Some(BUCKET_RULE)),
        ("a\"b".to_owned(), Some(BUCKET_RULE)),
        ("a#b".to_owned(), Some(BUCKET_RULE)),
        ("a$b".to_owned(), Some(BUCKET_RULE)),
        ("a%b".to_owned(), Some(BUCKET_RULE)),
        ("a&b".to_owned(), Some(BUCKET_RULE)),
        ("a'b".to_owned(), Some(BUCKET_RULE)),
        ("a(b".to_owned(), Some(BUCKET_RULE)),
        ("a)b".to_owned(), Some(BUCKET_RULE)),
        ("a*b".to_owned(), Some(BUCKET_RULE)),
        ("a+b".to_owned(), Some(BUCKET_RULE)),
        ("a,b".to_owned(), Some(BUCKET_RULE)),
        ("a-b".to_owned(), None),
        ("a.b".to_owned(), Some(BUCKET_RULE)),
        ("a/b".to_owned(), Some(BUCKET_RULE)),
        ("a:b".to_owned(), Some(BUCKET_RULE)),
        ("a;b".to_owned(), Some(BUCKET_RULE)),
        ("a<b".to_owned(), Some(BUCKET_RULE)),
        ("a=b".to_owned(), Some(BUCKET_RULE)),
        ("a>b".to_owned(), Some(BUCKET_RULE)),
        ("a?b".to_owned(), Some(BUCKET_RULE)),
        ("a@b".to_owned(), Some(BUCKET_RULE)),
        ("a[b".to_owned(), Some(BUCKET_RULE)),
        ("a\\b".to_owned(), Some(BUCKET_RULE)),
        ("a]b".to_owned(), Some(BUCKET_RULE)),
        ("a^b".to_owned(), Some(BUCKET_RULE)),
        ("a_b".to_owned(), Some(BUCKET_RULE)),
        ("a`b".to_owned(), Some(BUCKET_RULE)),
        ("a{b".to_owned(), Some(BUCKET_RULE)),
        ("a|b".to_owned(), Some(BUCKET_RULE)),
        ("a}b".to_owned(), Some(BUCKET_RULE)),
        ("a~b".to_owned(), Some(BUCKET_RULE)),
        ("Abc".to_owned(), Some(BUCKET_RULE)),
        ("ABC".to_owned(), Some(BUCKET_RULE)),
        ("\u{e9}".to_owned(), Some(BUCKET_RULE)),
        ("caf\u{e9}".to_owned(), Some(BUCKET_RULE)),
        ("\0".to_owned(), Some(BUCKET_RULE)),
        ("a\0b".to_owned(), Some(BUCKET_RULE)),
        ("-ab".to_owned(), Some(BUCKET_RULE)),
        ("..".to_owned(), Some(BUCKET_RULE)),
        ("../a".to_owned(), Some(BUCKET_RULE)),
        ("...".to_owned(), Some(BUCKET_RULE)),
    ]
}
