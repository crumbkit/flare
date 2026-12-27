//! The JSON Schema of [`ApiCode`] and of a field that holds one.

use super::ApiCode;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use std::borrow::Cow;

/// The schema lists every code's spelling with its title, so a caller reads
/// from the published schema which codes a refusal may hold.
impl JsonSchema for ApiCode {
    fn schema_name() -> Cow<'static, str> {
        "ApiCode".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        let codes: Vec<Schema> = Self::ALL
            .iter()
            .map(|code| {
                json_schema!({
                    "type": "string",
                    "const": code.text(),
                    "description": code.title(),
                })
            })
            .collect();
        json_schema!({
            "description": "The codes of the JSON API's refusals.",
            "oneOf": codes,
        })
    }
}

/// The schema of a field that holds an [`ApiCode`]: each known code, or any
/// other text, so a later release can add a code and its answers still match
/// this release's schema.
pub(crate) enum SentCode {}

impl JsonSchema for SentCode {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "SentCode".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "anyOf": [
                generator.subschema_for::<ApiCode>(),
                {"type": "string", "description": "A code that a newer server added."},
            ],
        })
    }
}
