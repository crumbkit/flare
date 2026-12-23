//! A consistent scan of the whole table for the items of one kind whose
//! attributes hold one value, which an operator's sign-out of one person
//! uses to find their sessions and their login codes.
//!
//! A scan reads every item of the table, page by page, and DynamoDB bills
//! each 4 KB it reads, so only a command that an operator runs by hand
//! calls it. Each page is one store call under the store's deadline, and a
//! page that fails fails the whole scan.

use crate::dynamodb::items::{ItemKind, attr, text};
use crate::dynamodb::retry::bounded;
use crate::dynamodb::{Table, error_code};

/// The partition keys of the items whose partition key starts with
/// `prefix` and whose attribute named by one of `attributes` holds
/// `value`.
pub(crate) async fn partitions_holding(
    table: &Table,
    prefix: &str,
    attributes: &[&str],
    value: &str,
    kind: ItemKind,
) -> Result<Vec<String>, ()> {
    let held = (0..attributes.len())
        .map(|at| format!("#a{at} = :value"))
        .collect::<Vec<_>>()
        .join(" OR ");
    let mut partitions = Vec::new();
    let mut start = None;
    loop {
        let mut request = table
            .client()
            .scan()
            .table_name(table.name())
            .consistent_read(true)
            .filter_expression(format!("begins_with(#pk, :prefix) AND ({held})"))
            .projection_expression("#pk")
            .expression_attribute_names("#pk", attr::PK)
            .expression_attribute_values(":prefix", text(prefix))
            .expression_attribute_values(":value", text(value))
            .set_exclusive_start_key(start);
        for (at, name) in attributes.iter().enumerate() {
            request = request.expression_attribute_names(format!("#a{at}"), *name);
        }
        let output = match bounded(request.send()).await {
            Ok(output) => output,
            Err(error) => {
                tracing::warn!(
                    call = "Scan",
                    item = kind.name(),
                    code = error_code(&error).as_str(),
                    "the table could not be scanned"
                );
                return Err(());
            }
        };
        for item in output.items() {
            match item.get(attr::PK) {
                Some(aws_sdk_dynamodb::types::AttributeValue::S(pk)) => partitions.push(pk.clone()),
                _ => return Err(()),
            }
        }
        match output.last_evaluated_key {
            Some(key) if !key.is_empty() => start = Some(key),
            _ => return Ok(partitions),
        }
    }
}
