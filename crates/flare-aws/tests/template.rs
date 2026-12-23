//! Pins the CloudFormation template to the code: the table's keys, the
//! bucket's protections, the bucket policy and the exact actions of the
//! managed policy. No stand-in enforces a bucket policy or IAM, so these
//! pins are the only check of them before a deployment.
#![cfg(test)]

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Value, json};

const TEMPLATE: &str = include_str!("../../../infra/flare-stores.template.json");

fn template() -> Value {
    serde_json::from_str(TEMPLATE).unwrap()
}

fn resource(name: &str) -> Value {
    template()["Resources"][name].clone()
}

#[test]
fn the_template_defines_exactly_the_table_the_bucket_its_policy_and_the_managed_policy() {
    let resources = template()["Resources"].as_object().unwrap().clone();
    let mut names: Vec<&str> = resources.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "FilesBucket",
            "FilesBucketPolicy",
            "FlareStoresPolicy",
            "SharesTable"
        ]
    );
    assert_eq!(resources["SharesTable"]["Type"], "AWS::DynamoDB::Table");
    assert_eq!(resources["FilesBucket"]["Type"], "AWS::S3::Bucket");
    assert_eq!(
        resources["FilesBucketPolicy"]["Type"],
        "AWS::S3::BucketPolicy"
    );
    assert_eq!(
        resources["FlareStoresPolicy"]["Type"],
        "AWS::IAM::ManagedPolicy"
    );
    assert_eq!(
        template()["Outputs"]["PolicyArn"]["Value"],
        json!({"Ref": "FlareStoresPolicy"})
    );
}

#[test]
fn the_table_has_string_keys_pk_and_sk_and_no_index() {
    let table = resource("SharesTable");
    let properties = &table["Properties"];
    assert_eq!(
        properties["KeySchema"],
        json!([
            {"AttributeName": "pk", "KeyType": "HASH"},
            {"AttributeName": "sk", "KeyType": "RANGE"}
        ])
    );
    assert_eq!(
        properties["AttributeDefinitions"],
        json!([
            {"AttributeName": "pk", "AttributeType": "S"},
            {"AttributeName": "sk", "AttributeType": "S"}
        ])
    );
    assert!(properties.get("GlobalSecondaryIndexes").is_none());
    assert!(properties.get("LocalSecondaryIndexes").is_none());
    assert_eq!(properties["TableName"], json!({"Ref": "TableName"}));
}

#[test]
fn the_table_deletes_expired_codes_tokens_label_slots_sessions_and_keys_through_its_ttl_attribute()
{
    let table = resource("SharesTable");
    assert_eq!(
        table["Properties"]["TimeToLiveSpecification"],
        json!({"AttributeName": "expires_at", "Enabled": true})
    );
}

#[test]
fn the_table_bills_on_demand_keeps_point_in_time_recovery_and_resists_deletion() {
    let table = resource("SharesTable");
    let properties = &table["Properties"];
    assert_eq!(properties["BillingMode"], "PAY_PER_REQUEST");
    assert_eq!(
        properties["PointInTimeRecoverySpecification"]["PointInTimeRecoveryEnabled"],
        true
    );
    assert_eq!(properties["DeletionProtectionEnabled"], true);
    assert_eq!(table["DeletionPolicy"], "Retain");
    assert_eq!(table["UpdateReplacePolicy"], "Retain");
}

#[test]
fn the_bucket_blocks_public_access_disables_acls_encrypts_and_is_kept() {
    let bucket = resource("FilesBucket");
    let properties = &bucket["Properties"];
    assert_eq!(
        properties["PublicAccessBlockConfiguration"],
        json!({
            "BlockPublicAcls": true,
            "BlockPublicPolicy": true,
            "IgnorePublicAcls": true,
            "RestrictPublicBuckets": true
        })
    );
    assert_eq!(
        properties["OwnershipControls"]["Rules"],
        json!([{"ObjectOwnership": "BucketOwnerEnforced"}])
    );
    assert_eq!(
        properties["BucketEncryption"]["ServerSideEncryptionConfiguration"],
        json!([{"ServerSideEncryptionByDefault": {"SSEAlgorithm": "AES256"}}])
    );
    assert!(properties.get("VersioningConfiguration").is_none());
    assert!(properties.get("WebsiteConfiguration").is_none());
    assert_eq!(bucket["DeletionPolicy"], "Retain");
    assert_eq!(bucket["UpdateReplacePolicy"], "Retain");
}

fn statement(policy: &Value, sid: &str) -> Value {
    policy["PolicyDocument"]["Statement"]
        .as_array()
        .unwrap()
        .iter()
        .find(|statement| statement["Sid"] == sid)
        .unwrap_or_else(|| panic!("no statement {sid}"))
        .clone()
}

#[test]
fn the_bucket_policy_denies_requests_without_tls_and_puts_without_if_none_match() {
    let policy = resource("FilesBucketPolicy")["Properties"].clone();
    assert_eq!(
        policy["PolicyDocument"]["Statement"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let tls = statement(&policy, "DenyWithoutTls");
    assert_eq!(tls["Effect"], "Deny");
    assert_eq!(tls["Principal"], "*");
    assert_eq!(tls["Action"], "s3:*");
    assert_eq!(
        tls["Condition"],
        json!({"Bool": {"aws:SecureTransport": "false"}})
    );
    let put = statement(&policy, "DenyPutWithoutIfNoneMatch");
    assert_eq!(put["Effect"], "Deny");
    assert_eq!(put["Action"], "s3:PutObject");
    assert_eq!(
        put["Condition"],
        json!({"Null": {"s3:if-none-match": "true"}})
    );
}

#[test]
fn the_managed_policy_allows_exactly_the_actions_the_stores_call() {
    let policy = resource("FlareStoresPolicy")["Properties"].clone();
    let statements = policy["PolicyDocument"]["Statement"].as_array().unwrap();
    assert_eq!(statements.len(), 4);
    assert!(
        statements
            .iter()
            .all(|statement| statement["Effect"] == "Allow")
    );
    let table = statement(&policy, "SharesTable");
    assert_eq!(
        table["Action"],
        json!([
            "dynamodb:GetItem",
            "dynamodb:BatchGetItem",
            "dynamodb:Query",
            "dynamodb:Scan",
            "dynamodb:PutItem",
            "dynamodb:UpdateItem",
            "dynamodb:DeleteItem",
            "dynamodb:ConditionCheckItem",
            "dynamodb:DescribeTable"
        ])
    );
    assert_eq!(
        table["Resource"],
        json!({"Fn::GetAtt": ["SharesTable", "Arn"]})
    );
    let objects = statement(&policy, "FilesObjects");
    // DeleteObject lets a failed create or publish, and the sweep, delete
    // the files no version lists; it reaches files/* and nothing else.
    assert_eq!(
        objects["Action"],
        json!(["s3:GetObject", "s3:PutObject", "s3:DeleteObject"])
    );
    assert_eq!(
        objects["Resource"],
        json!({"Fn::Sub": "${FilesBucket.Arn}/files/*"})
    );
    let teams = statement(&policy, "TeamsDocument");
    // A deployment that takes its teams from a document in the bucket
    // reads it under teams/, and flare never writes there.
    assert_eq!(teams["Action"], json!(["s3:GetObject"]));
    assert_eq!(
        teams["Resource"],
        json!({"Fn::Sub": "${FilesBucket.Arn}/teams/*"})
    );
    let bucket = statement(&policy, "FilesBucket");
    assert_eq!(bucket["Action"], json!(["s3:ListBucket"]));
    assert_eq!(
        bucket["Resource"],
        json!({"Fn::GetAtt": ["FilesBucket", "Arn"]})
    );
}

/// Every operation of the aws-sdk-dynamodb `Client` at the locked version,
/// each with the IAM action that authorises it. `transact_write_items` and
/// `transact_get_items` have no action of their own: DynamoDB authorises
/// each item of a transaction with the item's own action, which
/// `TRANSACTION_ITEMS` supplies. The PartiQL operations are authorised by
/// the statement's kind, so they map to a name no template grants, and a
/// call to one fails the test until its actions are worked out.
const CLIENT_OPERATIONS: &[(&str, Option<&str>)] = &[
    ("batch_execute_statement", Some("dynamodb:PartiQL*")),
    ("batch_get_item", Some("dynamodb:BatchGetItem")),
    ("batch_write_item", Some("dynamodb:BatchWriteItem")),
    (
        "cancel_bulk_operation",
        Some("dynamodb:CancelBulkOperation"),
    ),
    ("create_backup", Some("dynamodb:CreateBackup")),
    ("create_global_table", Some("dynamodb:CreateGlobalTable")),
    ("create_table", Some("dynamodb:CreateTable")),
    ("delete_backup", Some("dynamodb:DeleteBackup")),
    ("delete_item", Some("dynamodb:DeleteItem")),
    (
        "delete_resource_policy",
        Some("dynamodb:DeleteResourcePolicy"),
    ),
    ("delete_table", Some("dynamodb:DeleteTable")),
    ("describe_backup", Some("dynamodb:DescribeBackup")),
    (
        "describe_bulk_operation",
        Some("dynamodb:DescribeBulkOperation"),
    ),
    (
        "describe_continuous_backups",
        Some("dynamodb:DescribeContinuousBackups"),
    ),
    (
        "describe_contributor_insights",
        Some("dynamodb:DescribeContributorInsights"),
    ),
    ("describe_endpoints", Some("dynamodb:DescribeEndpoints")),
    ("describe_export", Some("dynamodb:DescribeExport")),
    (
        "describe_global_table",
        Some("dynamodb:DescribeGlobalTable"),
    ),
    (
        "describe_global_table_settings",
        Some("dynamodb:DescribeGlobalTableSettings"),
    ),
    ("describe_import", Some("dynamodb:DescribeImport")),
    (
        "describe_kinesis_streaming_destination",
        Some("dynamodb:DescribeKinesisStreamingDestination"),
    ),
    ("describe_limits", Some("dynamodb:DescribeLimits")),
    ("describe_table", Some("dynamodb:DescribeTable")),
    (
        "describe_table_replica_auto_scaling",
        Some("dynamodb:DescribeTableReplicaAutoScaling"),
    ),
    ("describe_time_to_live", Some("dynamodb:DescribeTimeToLive")),
    (
        "disable_kinesis_streaming_destination",
        Some("dynamodb:DisableKinesisStreamingDestination"),
    ),
    (
        "enable_kinesis_streaming_destination",
        Some("dynamodb:EnableKinesisStreamingDestination"),
    ),
    ("execute_statement", Some("dynamodb:PartiQL*")),
    ("execute_transaction", Some("dynamodb:PartiQL*")),
    (
        "export_table_to_point_in_time",
        Some("dynamodb:ExportTableToPointInTime"),
    ),
    ("get_item", Some("dynamodb:GetItem")),
    ("get_resource_policy", Some("dynamodb:GetResourcePolicy")),
    ("import_table", Some("dynamodb:ImportTable")),
    ("list_backups", Some("dynamodb:ListBackups")),
    ("list_bulk_operations", Some("dynamodb:ListBulkOperations")),
    (
        "list_contributor_insights",
        Some("dynamodb:ListContributorInsights"),
    ),
    ("list_exports", Some("dynamodb:ListExports")),
    ("list_global_tables", Some("dynamodb:ListGlobalTables")),
    ("list_imports", Some("dynamodb:ListImports")),
    ("list_tables", Some("dynamodb:ListTables")),
    ("list_tags_of_resource", Some("dynamodb:ListTagsOfResource")),
    ("put_item", Some("dynamodb:PutItem")),
    ("put_resource_policy", Some("dynamodb:PutResourcePolicy")),
    ("query", Some("dynamodb:Query")),
    (
        "restore_table_from_backup",
        Some("dynamodb:RestoreTableFromBackup"),
    ),
    (
        "restore_table_to_point_in_time",
        Some("dynamodb:RestoreTableToPointInTime"),
    ),
    ("scan", Some("dynamodb:Scan")),
    ("search_vectors", Some("dynamodb:SearchVectors")),
    ("start_bulk_put_items", Some("dynamodb:StartBulkPutItems")),
    ("tag_resource", Some("dynamodb:TagResource")),
    ("transact_get_items", None),
    ("transact_write_items", None),
    ("untag_resource", Some("dynamodb:UntagResource")),
    (
        "update_continuous_backups",
        Some("dynamodb:UpdateContinuousBackups"),
    ),
    (
        "update_contributor_insights",
        Some("dynamodb:UpdateContributorInsights"),
    ),
    ("update_global_table", Some("dynamodb:UpdateGlobalTable")),
    (
        "update_global_table_settings",
        Some("dynamodb:UpdateGlobalTableSettings"),
    ),
    ("update_item", Some("dynamodb:UpdateItem")),
    (
        "update_kinesis_streaming_destination",
        Some("dynamodb:UpdateKinesisStreamingDestination"),
    ),
    ("update_table", Some("dynamodb:UpdateTable")),
    (
        "update_table_replica_auto_scaling",
        Some("dynamodb:UpdateTableReplicaAutoScaling"),
    ),
    ("update_time_to_live", Some("dynamodb:UpdateTimeToLive")),
];

/// The item kinds of a transaction, each with the action DynamoDB checks
/// for an item of that kind.
const TRANSACTION_ITEMS: &[(&str, &str)] = &[
    ("TransactWriteItem::builder().put(", "dynamodb:PutItem"),
    (
        "TransactWriteItem::builder().update(",
        "dynamodb:UpdateItem",
    ),
    (
        "TransactWriteItem::builder().delete(",
        "dynamodb:DeleteItem",
    ),
    (
        "TransactWriteItem::builder().condition_check(",
        "dynamodb:ConditionCheckItem",
    ),
    ("TransactGetItem::builder().get(", "dynamodb:GetItem"),
];

/// The text of each source file of flare-aws that runs outside tests, with
/// all whitespace removed so that a call chain rustfmt splits across lines
/// reads as one string.
fn source_without_whitespace(dir: &Path, sources: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        if path.is_dir() {
            if name != "tests" {
                source_without_whitespace(&path, sources);
            }
        } else if name.ends_with(".rs") && name != "tests.rs" && name != "testing.rs" {
            let text = std::fs::read_to_string(&path).unwrap();
            let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            sources.push((path.display().to_string(), compact));
        }
    }
}

/// Reads flare-aws's source as text and finds each DynamoDB call by the
/// SDK's argument-free method that starts it, such as `.get_item()`, and
/// each transaction item by its builder, such as
/// `TransactWriteItem::builder().put(`. A text search is enough while every
/// call is written as a method chain on the client. It misses a call
/// written another way, such as `Client::scan(&client)`, of which flare-aws
/// has none; a `syn` walk of the source replaces it if one is ever needed.
#[test]
fn every_dynamodb_operation_flare_aws_calls_is_granted_and_nothing_more() {
    let mut sources = Vec::new();
    source_without_whitespace(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut sources,
    );
    let mut needed: BTreeSet<String> = BTreeSet::new();
    for (_, text) in &sources {
        for (method, action) in CLIENT_OPERATIONS {
            if let Some(action) = action
                && text.contains(&format!(".{method}()"))
            {
                needed.insert((*action).to_owned());
            }
        }
        for (builder, action) in TRANSACTION_ITEMS {
            if text.contains(builder) {
                needed.insert((*action).to_owned());
            }
        }
    }
    let policy = resource("FlareStoresPolicy")["Properties"].clone();
    let granted: BTreeSet<String> = statement(&policy, "SharesTable")["Action"]
        .as_array()
        .unwrap()
        .iter()
        .map(|action| action.as_str().unwrap().to_owned())
        .collect();
    let missing: Vec<&String> = needed.difference(&granted).collect();
    let unused: Vec<&String> = granted.difference(&needed).collect();
    assert!(
        missing.is_empty() && unused.is_empty(),
        "the SharesTable statement does not grant {missing:?}, which flare-aws calls, \
         and grants {unused:?}, which no source of flare-aws calls"
    );
}

const HOSTING: &str = include_str!("../../../docs/hosting.md");

/// CloudFormation refuses to create or update a stack that holds an IAM
/// resource unless the command acknowledges `CAPABILITY_IAM`, and a named
/// IAM resource needs `CAPABILITY_NAMED_IAM` instead. The template's IAM
/// resources carry no name, so each `aws cloudformation deploy` command in
/// docs/hosting.md passes `--capabilities CAPABILITY_IAM`.
#[test]
fn the_documented_stack_deploy_acknowledges_the_template_s_unnamed_iam_policy() {
    let resources = template()["Resources"].as_object().unwrap().clone();
    let iam: Vec<&Value> = resources
        .values()
        .filter(|resource| {
            resource["Type"]
                .as_str()
                .is_some_and(|kind| kind.starts_with("AWS::IAM::"))
        })
        .collect();
    assert!(!iam.is_empty());
    for resource in iam {
        let properties = resource["Properties"].as_object().unwrap();
        for name in ["ManagedPolicyName", "RoleName", "UserName", "GroupName"] {
            assert!(
                !properties.contains_key(name),
                "a named IAM resource needs CAPABILITY_NAMED_IAM in the documented command"
            );
        }
    }
    let commands: Vec<String> = HOSTING
        .split("aws cloudformation deploy")
        .skip(1)
        .map(|rest| rest.split("```").next().unwrap().replace("\\\n", " "))
        .collect();
    assert!(!commands.is_empty());
    for command in commands {
        assert!(
            command.contains("--capabilities CAPABILITY_IAM"),
            "this deploy command does not pass --capabilities CAPABILITY_IAM:{command}"
        );
    }
}
