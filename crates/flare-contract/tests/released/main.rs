//! The API schema keeps every shape that flare's last release published, so
//! a pull request that would break a released client fails (SVC-3).
//!
//! `schema/released/flare-api.schema.json` is the schema of the newest
//! release tag, and `schema/released/breaks.json` admits each intended break
//! with its date and reason. docs/releasing.md says when both change.
#![cfg(test)]

mod compare;

use std::collections::BTreeMap;

use serde_json::{Value, json};

const RELEASED: &str = include_str!("../../../../schema/released/flare-api.schema.json");
const CURRENT: &str = include_str!("../../../../schema/flare-api.schema.json");
const BREAKS: &str = include_str!("../../../../schema/released/breaks.json");

/// The definitions that a client sends and the server reads. A definition
/// that one of them uses is read by the server too.
const REQUESTS: &[&str] = &[
    "ShareRequest",
    "VersionRequest",
    "GrantRequest",
    "ExchangeRequest",
    "RevokeRequest",
    "TeamRequest",
    "MembersRequest",
    "TransferRequest",
    "NewComment",
    "CommentEdit",
];

/// The definitions that a client sends and the server answers in the same
/// shape.
const BOTH: &[&str] = &["SeenMarker", "NamedCursor"];

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

/// The breaks of `current` against the released copy.
fn found(current: &Value) -> BTreeMap<String, String> {
    compare::breaks(&parse(RELEASED), current, REQUESTS, BOTH).unwrap()
}

/// The current schema with `edit` made to the definition `name`.
fn edited(name: &str, edit: impl FnOnce(&mut Value)) -> Value {
    let mut current = parse(CURRENT);
    edit(current.pointer_mut(&format!("/$defs/{name}")).unwrap());
    current
}

fn assert_breaks_at(found: &BTreeMap<String, String>, at: &str) {
    assert!(found.contains_key(at), "no break at {at}: {found:#?}");
}

fn push(value: &mut Value, pointer: &str, item: Value) {
    value
        .pointer_mut(pointer)
        .unwrap()
        .as_array_mut()
        .unwrap()
        .push(item);
}

fn insert(value: &mut Value, pointer: &str, key: &str, item: Value) {
    value
        .pointer_mut(pointer)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .insert(key.to_owned(), item);
}

#[test]
fn the_current_schema_keeps_every_shape_that_the_last_release_published() {
    let found = found(&parse(CURRENT));
    let problems = compare::unadmitted(&found, &parse(BREAKS));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn a_reply_that_loses_a_required_field_breaks() {
    let current = edited("Shared", |shared| {
        shared["properties"]
            .as_object_mut()
            .unwrap()
            .remove("granted");
        shared["required"] = json!(["share", "responds_to"]);
    });
    assert_breaks_at(&found(&current), "/$defs/Shared/properties/granted");
}

#[test]
fn a_reply_that_gains_an_optional_field_keeps_its_shape() {
    let current = edited("Shared", |shared| {
        insert(shared, "/properties", "note", json!({"type": "string"}));
    });
    assert_eq!(found(&current), BTreeMap::new());
}

#[test]
fn a_required_reply_field_that_becomes_optional_breaks() {
    let current = edited("Shared", |shared| {
        shared["required"] = json!(["share", "responds_to"]);
    });
    assert_breaks_at(&found(&current), "/$defs/Shared/properties/granted");
}

#[test]
fn a_reply_field_that_changes_type_or_may_be_null_breaks() {
    let current = edited("TokenIssued", |issued| {
        issued["properties"]["id"]["type"] = json!("integer");
        issued["properties"]["token"]["type"] = json!(["string", "null"]);
    });
    let found = found(&current);
    assert_breaks_at(&found, "/$defs/TokenIssued/properties/id/type");
    assert_breaks_at(&found, "/$defs/TokenIssued/properties/token/type");
}

#[test]
fn a_reply_field_that_can_no_longer_be_null_keeps_its_shape() {
    let current = edited("ProblemDocument", |problem| {
        problem["properties"]["detail"]["type"] = json!("string");
    });
    assert_eq!(found(&current), BTreeMap::new());
}

#[test]
fn a_new_field_in_a_reply_that_refuses_unknown_fields_breaks() {
    let current = edited("SeenMarker", |marker| {
        insert(marker, "/properties", "page", json!({"type": "string"}));
    });
    assert_breaks_at(&found(&current), "/$defs/SeenMarker/properties/page");
}

#[test]
fn a_request_that_requires_a_new_field_breaks() {
    let current = edited("ShareRequest", |request| {
        insert(request, "/properties", "note", json!({"type": "string"}));
        push(request, "/required", json!("note"));
    });
    assert_breaks_at(&found(&current), "/$defs/ShareRequest/required/note");
}

#[test]
fn a_request_that_gains_an_optional_field_or_stops_requiring_one_keeps_its_shape() {
    let current = edited("ShareRequest", |request| {
        insert(request, "/properties", "note", json!({"type": "string"}));
        request["required"] = json!(["title", "format"]);
    });
    assert_eq!(found(&current), BTreeMap::new());
}

#[test]
fn a_request_that_refuses_a_value_it_accepted_breaks() {
    let current = edited("Format", |format| {
        format["oneOf"].as_array_mut().unwrap().pop();
    });
    assert_breaks_at(&found(&current), "/$defs/Format/oneOf/const:html");
}

#[test]
fn a_changed_limit_breaks_and_a_request_limit_that_goes_keeps_its_shape() {
    let narrower = edited("SeenMarker", |marker| {
        marker["properties"]["version"]["minimum"] = json!(1);
    });
    assert_breaks_at(
        &found(&narrower),
        "/$defs/SeenMarker/properties/version/minimum",
    );
    // flare has no number that only requests use, so these are schemas of
    // one request.
    let request = |minimum: Option<i64>| {
        let mut n = json!({"type": "integer"});
        if let Some(minimum) = minimum {
            n["minimum"] = json!(minimum);
        }
        json!({"$defs": {"Count": {"type": "object", "properties": {"n": n}, "required": ["n"]}}})
    };
    let gone = compare::breaks(&request(Some(0)), &request(None), &["Count"], &[]).unwrap();
    assert_eq!(gone, BTreeMap::new());
    let added = compare::breaks(&request(None), &request(Some(0)), &["Count"], &[]).unwrap();
    assert_breaks_at(&added, "/$defs/Count/properties/n/minimum");
}

#[test]
fn a_new_value_in_a_reply_keeps_its_shape() {
    for (name, keyword) in [
        ("GrantState", "oneOf"),
        ("ApiCode", "oneOf"),
        ("Audience", "anyOf"),
    ] {
        let current = edited(name, |values| {
            push(
                values,
                &format!("/{keyword}"),
                json!({"const": "new", "type": "string"}),
            );
        });
        assert_eq!(found(&current), BTreeMap::new(), "{name}");
    }
}

#[test]
fn a_reply_variant_that_changes_inside_breaks() {
    let current = edited("Recovery", |recovery| {
        recovery["oneOf"][0]["properties"]["call"]["type"] = json!("integer");
    });
    assert_breaks_at(
        &found(&current),
        "/$defs/Recovery/oneOf/kind=run/properties/call/type",
    );
}

#[test]
fn a_removed_definition_breaks() {
    let mut current = parse(CURRENT);
    current["$defs"].as_object_mut().unwrap().remove("Revoked");
    assert_breaks_at(&found(&current), "/$defs/Revoked");
}

#[test]
fn a_schema_keyword_that_the_comparison_does_not_know_fails_it() {
    let current = edited("TokenIssued", |issued| {
        insert(issued, "/properties/id", "pattern", json!("^t"));
    });
    let refused = compare::breaks(&parse(RELEASED), &current, REQUESTS, BOTH).unwrap_err();
    assert!(refused.contains("pattern"), "{refused}");
}

#[test]
fn a_request_name_that_the_released_schema_lacks_fails_the_comparison() {
    let current = parse(CURRENT);
    let refused =
        compare::breaks(&parse(RELEASED), &current, &["NoSuchRequest"], BOTH).unwrap_err();
    assert!(refused.contains("NoSuchRequest"), "{refused}");
}

#[test]
fn a_dated_entry_admits_the_break_at_its_place_and_nothing_else() {
    let current = edited("Format", |format| {
        format["oneOf"].as_array_mut().unwrap().pop();
    });
    let found = found(&current);
    let at = "/$defs/Format/oneOf/const:html";
    let admitted = json!({"breaks": [
        {"date": "2027-01-04", "at": at, "reason": "No released client shares HTML."}
    ]});
    assert_eq!(compare::unadmitted(&found, &admitted), Vec::<String>::new());
    let elsewhere = json!({"breaks": [
        {"date": "2027-01-04", "at": "/$defs/Revoked", "reason": "Wrong place."}
    ]});
    let problems = compare::unadmitted(&found, &elsewhere);
    assert_eq!(problems.len(), 2, "{problems:#?}");
    assert!(problems.iter().any(|problem| problem.starts_with(at)));
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("admits no break"))
    );
}

#[test]
fn an_entry_without_a_date_a_place_or_a_reason_fails() {
    let current = edited("Format", |format| {
        format["oneOf"].as_array_mut().unwrap().pop();
    });
    let found = found(&current);
    let at = "/$defs/Format/oneOf/const:html";
    for entry in [
        json!({"at": at, "reason": "No date."}),
        json!({"date": "2027-01-04", "reason": "No place."}),
        json!({"date": "2027-13-45", "at": at, "reason": "No such day."}),
        json!({"date": "4 January", "at": at, "reason": "A date in words."}),
        json!({"date": "2027-01-04", "at": at}),
        json!({"date": "2027-01-04", "at": at, "reason": ""}),
    ] {
        let problems = compare::unadmitted(&found, &json!({ "breaks": [entry] }));
        assert!(!problems.is_empty(), "{entry} was accepted");
    }
}

#[test]
fn a_reply_whose_variants_become_another_type_breaks() {
    let current = edited("GrantState", |state| *state = json!({"type": "integer"}));
    assert_breaks_at(&found(&current), "/$defs/GrantState/oneOf");
}

#[test]
fn a_reply_variant_that_points_elsewhere_or_changes_type_breaks() {
    let current = edited("Comment", |comment| {
        comment["properties"]["anchor"]["anyOf"][0] = json!({"$ref": "#/$defs/Reply"});
    });
    assert_breaks_at(
        &found(&current),
        "/$defs/Comment/properties/anchor/anyOf/ref:Reply",
    );
    let current = edited("Audience", |audience| {
        audience["anyOf"][2] = json!({"type": "integer"});
    });
    assert_breaks_at(&found(&current), "/$defs/Audience/anyOf/type:integer");
}

#[test]
fn a_reply_variant_that_gains_a_description_keeps_its_shape() {
    let current = edited("Recovery", |recovery| {
        recovery["oneOf"][0]["description"] = json!("Run a command.");
    });
    assert_eq!(found(&current), BTreeMap::new());
}

#[test]
fn a_request_that_accepts_a_new_value_keeps_its_shape() {
    let current = edited("Format", |format| {
        push(format, "/oneOf", json!({"const": "text", "type": "string"}));
    });
    assert_eq!(found(&current), BTreeMap::new());
}

#[test]
fn a_reply_that_requires_a_new_field_keeps_its_shape() {
    let current = edited("Shared", |shared| {
        insert(shared, "/properties", "note", json!({"type": "string"}));
        push(shared, "/required", json!("note"));
    });
    assert_eq!(found(&current), BTreeMap::new());
}

#[test]
fn a_map_schema_an_unknown_root_keyword_or_one_in_a_new_definition_fails_the_comparison() {
    let map = edited("Shared", |shared| {
        shared["additionalProperties"] = json!({"type": "string"});
    });
    let mut root = parse(CURRENT);
    root["$id"] = json!("flare");
    let mut added = parse(CURRENT);
    insert(
        &mut added,
        "/$defs",
        "Later",
        json!({"type": "string", "pattern": "^a"}),
    );
    for (current, word) in [
        (map, "additionalProperties"),
        (root, "$id"),
        (added, "pattern"),
    ] {
        let refused = compare::breaks(&parse(RELEASED), &current, REQUESTS, BOTH).unwrap_err();
        assert!(refused.contains(word), "{refused}");
    }
}

#[test]
fn a_definition_that_refers_back_to_itself_is_compared_once() {
    let schema = |kind: &str| {
        json!({"$defs": {"Node": {
            "type": "object",
            "properties": {"next": {"$ref": "#/$defs/Node"}, "name": {"type": kind}},
            "required": ["name"],
        }}})
    };
    let found = compare::breaks(&schema("string"), &schema("integer"), &[], &[]).unwrap();
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_breaks_at(&found, "/$defs/Node/properties/name/type");
}

#[test]
fn two_variants_with_one_key_fail_the_comparison() {
    let mut current = parse(CURRENT);
    let tagged = |name: &str| json!({"type": "object", "properties": {name: {"type": "string"}}, "required": [name]});
    let twins = json!({"oneOf": [tagged("Run"), tagged("Hint")]});
    insert(&mut current, "/$defs", "Later", twins);
    let refused = compare::breaks(&parse(RELEASED), &current, REQUESTS, BOTH).unwrap_err();
    assert!(refused.contains("/$defs/Later/oneOf"), "{refused}");
}

#[test]
fn a_new_reply_value_of_a_type_the_field_did_not_have_breaks() {
    let current = edited("ApiCode", |code| {
        push(code, "/oneOf", json!({"const": 404, "type": "integer"}));
    });
    assert_breaks_at(&found(&current), "/$defs/ApiCode/oneOf/const:404");
}

#[test]
fn a_new_reply_value_without_a_type_breaks_beside_a_reference() {
    // The bare `$ref` variant has no `type` either, so an untyped value once matched it.
    let current = edited("ProblemDocument", |problem| {
        push(problem, "/properties/code/anyOf", json!({"const": 5}));
    });
    let at = "/$defs/ProblemDocument/properties/code/anyOf/const:5";
    assert_breaks_at(&found(&current), at);
}

#[test]
fn a_new_reply_value_of_the_null_type_keeps_its_shape_where_null_was_allowed() {
    // The JSON null type is a type the field had, unlike a missing `type`.
    let current = edited("Comment", |comment| {
        let value = json!({"const": null, "type": "null"});
        push(comment, "/properties/anchor/anyOf", value);
    });
    assert_eq!(found(&current), BTreeMap::new());
}

#[test]
fn an_items_list_fails_the_comparison() {
    let mut current = parse(CURRENT);
    let list = json!({"type": "array", "items": [{"type": "string", "pattern": "^a"}]});
    insert(&mut current, "/$defs", "Later", list);
    let refused = compare::breaks(&parse(RELEASED), &current, REQUESTS, BOTH).unwrap_err();
    assert!(refused.contains("/$defs/Later/items"), "{refused}");
}
