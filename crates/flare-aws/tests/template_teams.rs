//! Pins what the bucket lets a deployment's sync job do with the teams
//! document: the bucket refuses a put without `If-None-Match` only under
//! `files/`, so the sync job can replace `teams/<name>`, while flare itself
//! may only read under `teams/` and writes only files.
#![cfg(test)]

use serde_json::{Value, json};
use std::path::Path;

const TEMPLATE: &str = include_str!("../../../infra/flare-stores.template.json");

fn statement(resource: &str, sid: &str) -> Value {
    let template: Value = serde_json::from_str(TEMPLATE).unwrap();
    let properties = &template["Resources"][resource]["Properties"];
    properties["PolicyDocument"]["Statement"]
        .as_array()
        .unwrap()
        .iter()
        .find(|statement| statement["Sid"] == sid)
        .unwrap_or_else(|| panic!("{resource} has no statement {sid}"))
        .clone()
}

#[test]
fn the_bucket_refuses_a_put_without_if_none_match_only_under_files() {
    let put = statement("FilesBucketPolicy", "DenyPutWithoutIfNoneMatch");
    assert_eq!(
        put["Resource"],
        json!({"Fn::Sub": "${FilesBucket.Arn}/files/*"})
    );
}

#[test]
fn flare_may_only_read_the_teams_document() {
    let teams = statement("FlareStoresPolicy", "TeamsDocument");
    assert_eq!(teams["Action"], json!(["s3:GetObject"]));
    assert_eq!(
        teams["Resource"],
        json!({"Fn::Sub": "${FilesBucket.Arn}/teams/*"})
    );
    let files = statement("FlareStoresPolicy", "FilesObjects");
    assert_eq!(
        files["Resource"],
        json!({"Fn::Sub": "${FilesBucket.Arn}/files/*"})
    );
}

/// Every Rust source file under `dir`, with its path.
fn sources(dir: &Path, found: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            found.push((path.display().to_string(), text));
        }
    }
}

#[test]
fn flare_puts_objects_only_where_it_writes_files() {
    let mut found = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut found,
    );
    let putting: Vec<&str> = found
        .iter()
        .filter(|(_, text)| text.contains(".put_object()"))
        .map(|(path, _)| path.as_str())
        .collect();
    assert_eq!(putting.len(), 1, "{putting:?}");
    assert!(putting[0].ends_with("src/s3/files.rs"), "{putting:?}");
}
