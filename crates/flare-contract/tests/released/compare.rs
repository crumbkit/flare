//! Stub.

use std::collections::BTreeMap;

use serde_json::Value;

/// Stub.
pub(crate) fn breaks(
    _released: &Value,
    _current: &Value,
    _requests: &[&str],
    _both: &[&str],
) -> Result<BTreeMap<String, String>, String> {
    Ok(BTreeMap::new())
}

/// Stub.
pub(crate) fn unadmitted(_found: &BTreeMap<String, String>, _breaks: &Value) -> Vec<String> {
    Vec::new()
}
