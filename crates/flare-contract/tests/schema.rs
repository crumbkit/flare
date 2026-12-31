//! The committed JSON Schema in `schema/` matches the contract's types, so
//! CI fails when a request, response or problem type changes without it.
#![cfg(test)]

use flare_contract::schema;

const COMMITTED: &str = include_str!("../../../schema/flare-api.schema.json");

#[test]
fn the_committed_schema_matches_the_contracts_types() {
    if let Err(drift) = schema::check(COMMITTED) {
        panic!("{drift}");
    }
}

#[test]
fn the_schema_check_fails_when_the_committed_schema_drifts() {
    let drifted = COMMITTED.replacen("\"title\"", "\"heading\"", 1);
    assert_ne!(drifted, COMMITTED);
    let drift = schema::check(&drifted).unwrap_err();
    assert!(
        drift
            .to_string()
            .contains("cargo run -p flare-contract --example schema")
    );
}

#[test]
fn the_schema_names_every_request_response_and_problem_type() {
    let generated: serde_json::Value = serde_json::from_str(&schema::generate()).unwrap();
    let defs = generated["$defs"].as_object().unwrap();
    for name in [
        "ShareRequest",
        "VersionRequest",
        "GrantRequest",
        "Shared",
        "ShareSummary",
        "ShareList",
        "OpenedShare",
        "ActivityPage",
        "ActivityItem",
        "ExchangeRequest",
        "TokenIssued",
        "ProblemDocument",
        "RevokeRequest",
        "Revoked",
        "GrantList",
        "GrantEntry",
        "RecipientList",
        "RecipientEntry",
        "RecipientForgotten",
        "EveryoneChoice",
        "TeamRequest",
        "MembersRequest",
        "TeamSummary",
        "TeamList",
        "TeamShown",
        "MembersChanged",
        "TeamDeleted",
        "TransferRequest",
        "Comment",
        "Reply",
        "CommentThread",
        "CommentOrReply",
        "NewComment",
        "CommentEdit",
        "NamedCursor",
        "RenderedDocument",
        "DocumentBody",
    ] {
        assert!(defs.contains_key(name), "{name} is missing");
    }
}

#[test]
fn a_reply_has_a_parent_and_no_replies_so_a_second_level_cannot_be_written() {
    let generated: serde_json::Value = serde_json::from_str(&schema::generate()).unwrap();
    let defs = &generated["$defs"];
    let reply = defs["Reply"]["properties"].as_object().unwrap();
    assert!(reply.contains_key("parent"));
    assert!(!reply.contains_key("replies"));
    let comment = defs["Comment"]["properties"].as_object().unwrap();
    assert!(comment.contains_key("replies"));
    assert!(!comment.contains_key("parent"));
}

#[test]
fn the_activity_item_kinds_are_response_comment_reply_edited_and_deleted() {
    let generated: serde_json::Value = serde_json::from_str(&schema::generate()).unwrap();
    let kinds: Vec<&str> = generated["$defs"]["ActivityItem"]["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|variant| variant["properties"]["kind"]["const"].as_str())
        .collect();
    assert_eq!(kinds, ["response", "comment", "reply", "edited", "deleted"]);
}

#[test]
fn a_share_list_leaves_next_out_when_no_entry_follows_and_names_it_when_one_does() {
    let last = flare_contract::ShareList {
        items: Vec::new(),
        more: false,
        next: None,
    };
    let value = serde_json::to_value(&last).unwrap();
    assert_eq!(value, serde_json::json!({"items": [], "more": false}));
    let first = flare_contract::ShareList {
        items: Vec::new(),
        more: true,
        next: Some("fs1.cursor".to_owned()),
    };
    let value = serde_json::to_value(&first).unwrap();
    assert_eq!(value["next"], "fs1.cursor");
    let read: flare_contract::ShareList =
        serde_json::from_value(serde_json::json!({"items": [], "more": false})).unwrap();
    assert_eq!(read.next, None);
}

#[test]
fn a_directory_team_summary_has_no_owner_or_created_time_and_says_who_keeps_it() {
    use flare_contract::{TeamManagedBy, TeamRole, TeamSummary};
    let directory = TeamSummary {
        name: "design".to_owned(),
        managed_by: TeamManagedBy::Directory,
        role: TeamRole::Member,
        members: 2,
    };
    let written = serde_json::to_value(&directory).unwrap();
    assert_eq!(
        written,
        serde_json::json!({
            "name": "design",
            "managed_by": "directory",
            "role": "member",
            "members": 2,
        })
    );
    assert_eq!(
        serde_json::from_value::<TeamSummary>(written).unwrap(),
        directory
    );
}

#[test]
fn a_flare_team_summary_always_has_an_owner_and_a_created_time() {
    use flare_contract::{TeamManagedBy, TeamRole, TeamSummary};
    let kept = TeamSummary {
        name: "design".to_owned(),
        managed_by: TeamManagedBy::Flare {
            owner: "ana@example.com".to_owned(),
            created: "2026-11-23T10:00:00Z".to_owned(),
        },
        role: TeamRole::Owner,
        members: 1,
    };
    let written = serde_json::to_value(&kept).unwrap();
    assert_eq!(
        written,
        serde_json::json!({
            "name": "design",
            "owner": "ana@example.com",
            "managed_by": "flare",
            "role": "owner",
            "members": 1,
            "created": "2026-11-23T10:00:00Z",
        })
    );
    for missing in ["owner", "created"] {
        let mut without = written.clone();
        without.as_object_mut().unwrap().remove(missing);
        let refused = serde_json::from_value::<TeamSummary>(without).unwrap_err();
        assert!(refused.to_string().contains(missing), "{refused}");
    }
}

#[test]
fn a_team_summary_that_does_not_say_who_keeps_the_team_is_refused() {
    use flare_contract::TeamSummary;
    let mut summary = serde_json::json!({
        "name": "design",
        "owner": "ana@example.com",
        "managed_by": "flare",
        "role": "owner",
        "members": 1,
        "created": "2026-11-23T10:00:00Z",
    });
    assert!(serde_json::from_value::<TeamSummary>(summary.clone()).is_ok());
    summary.as_object_mut().unwrap().remove("managed_by");
    let refused = serde_json::from_value::<TeamSummary>(summary).unwrap_err();
    assert!(refused.to_string().contains("managed_by"), "{refused}");
}

#[test]
fn a_listed_grants_role_is_admin_or_reader_and_never_owner() {
    let generated: serde_json::Value = serde_json::from_str(&schema::generate()).unwrap();
    let defs = &generated["$defs"];
    let reference = defs["GrantEntry"]["properties"]["role"]["$ref"]
        .as_str()
        .unwrap();
    let name = reference.rsplit('/').next().unwrap();
    let roles: Vec<&str> = defs[name]["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|variant| variant["const"].as_str())
        .collect();
    assert_eq!(roles, ["admin", "reader"]);
    let owner = serde_json::json!({
        "grantee": "ana@example.com", "kind": "person", "role": "owner",
        "state": "active", "granted_by": "ana@example.com",
        "created": "2026-11-23T10:00:00Z",
    });
    assert!(serde_json::from_value::<flare_contract::GrantEntry>(owner).is_err());
}

#[test]
fn the_schema_names_the_audiences_and_reading_accepts_an_audience_a_later_server_adds() {
    let generated: serde_json::Value = serde_json::from_str(&schema::generate()).unwrap();
    let named: Vec<&str> = generated["$defs"]["Audience"]["anyOf"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|variant| variant["const"].as_str())
        .collect();
    assert_eq!(named, ["admitted", "signed-in"]);
    let entry = serde_json::json!({
        "grantee": "everyone", "kind": "everyone", "role": "reader", "state": "active",
        "granted_by": "ana@example.com", "created": "2026-12-13T10:00:00Z",
        "audience": "a-later-audience",
    });
    let read: flare_contract::GrantEntry = serde_json::from_value(entry).unwrap();
    assert_eq!(read.audience.as_deref(), Some("a-later-audience"));
    let choice = serde_json::json!({"kind": "available", "audience": "a-later-audience"});
    assert_eq!(
        serde_json::from_value::<flare_contract::EveryoneChoice>(choice).unwrap(),
        flare_contract::EveryoneChoice::Available {
            audience: "a-later-audience".to_owned()
        }
    );
}

#[test]
fn a_rendered_document_holds_the_html_of_a_markdown_version_and_only_the_format_of_an_html_one() {
    use flare_contract::{Cursor, DocumentBody, RenderedDocument};
    let markdown = RenderedDocument {
        share: "f1".to_owned(),
        title: "Sailings".to_owned(),
        version: 1,
        latest: 2,
        cursor: Some(Cursor::new(42)),
        document: DocumentBody::Markdown {
            html: "<p>One sails.</p>\n".to_owned(),
        },
    };
    let written = serde_json::to_value(&markdown).unwrap();
    assert_eq!(
        written,
        serde_json::json!({
            "share": "f1",
            "title": "Sailings",
            "version": 1,
            "latest": 2,
            "cursor": "fc1.AAAAAAAAACo",
            "document": {"format": "markdown", "html": "<p>One sails.</p>\n"},
        })
    );
    assert_eq!(
        serde_json::from_value::<RenderedDocument>(written).unwrap(),
        markdown
    );
    let html = RenderedDocument {
        cursor: None,
        document: DocumentBody::Html {},
        ..markdown
    };
    let written = serde_json::to_value(&html).unwrap();
    assert_eq!(written["document"], serde_json::json!({"format": "html"}));
    assert!(written.get("cursor").is_none(), "{written}");
}

#[test]
fn the_schema_of_a_rendered_document_names_each_format_and_writes_the_cursor_as_text() {
    let generated: serde_json::Value = serde_json::from_str(&schema::generate()).unwrap();
    let defs = &generated["$defs"];
    let document = &defs["RenderedDocument"];
    let mut required: Vec<&str> = document["required"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect();
    required.sort_unstable();
    assert_eq!(
        required,
        ["document", "latest", "share", "title", "version"]
    );
    assert_eq!(
        document["properties"]["cursor"]["type"],
        serde_json::json!(["string", "null"])
    );
    let formats: Vec<&str> = defs["DocumentBody"]["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|variant| variant["properties"]["format"]["const"].as_str())
        .collect();
    assert_eq!(formats, ["markdown", "html"]);
}
