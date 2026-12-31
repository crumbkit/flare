//! Every share API route that names a share, team, comment, cursor or
//! token in its path or query refuses a malformed one with the code it
//! has always answered, and a well-formed one that names an existing thing
//! passes the same route. The table was written against the routes before
//! the handler parsed the ids itself, and pins each route's code so a
//! client that reads it sees no change.

use crate::api::Api;
use serde_json::{Value, json};

fn code(body: &Value) -> &str {
    body["code"].as_str().unwrap_or_default()
}

/// A share id, a comment id and a token id that are not 32 hexadecimal
/// characters, a team name with capitals, and a cursor name with a space.
const BAD_ID: &str = "not-hex";
const BAD_TEAM: &str = "Design";
const BAD_CURSOR: &str = "bad%20name";

/// One request: its method, its path and query, its JSON body if it takes
/// one, and the status and code a malformed id answers.
struct Row {
    method: &'static str,
    path: String,
    body: Option<Value>,
    status: u16,
    code: &'static str,
}

fn row(
    method: &'static str,
    path: String,
    body: Option<Value>,
    status: u16,
    code: &'static str,
) -> Row {
    Row {
        method,
        path,
        body,
        status,
        code,
    }
}

/// Every route with a malformed id, and the share `flare` that the
/// routes needing a second, well-formed value name.
fn malformed(flare: &str) -> Vec<Row> {
    let share = "flare::shares::not_found";
    let team = "flare::teams::not_found";
    let version = json!({"format": "markdown", "content": "# Plan\n"});
    let with = json!({"with": ["bob@example.com"]});
    vec![
        row("GET", format!("/api/shares/{BAD_ID}"), None, 404, share),
        row(
            "POST",
            format!("/api/shares/{BAD_ID}/versions"),
            Some(version),
            404,
            share,
        ),
        row(
            "GET",
            format!("/api/shares/{BAD_ID}/responses"),
            None,
            404,
            share,
        ),
        row(
            "GET",
            format!("/api/shares/{BAD_ID}/document"),
            None,
            404,
            share,
        ),
        row(
            "POST",
            format!("/api/grants/{BAD_ID}"),
            Some(with.clone()),
            404,
            share,
        ),
        row("GET", format!("/api/grants/{BAD_ID}"), None, 404, share),
        row(
            "DELETE",
            format!("/api/grants/{BAD_ID}"),
            Some(with.clone()),
            404,
            share,
        ),
        row("GET", format!("/api/teams/{BAD_TEAM}"), None, 404, team),
        row("DELETE", format!("/api/teams/{BAD_TEAM}"), None, 404, team),
        row(
            "PUT",
            format!("/api/teams/{BAD_TEAM}/owner"),
            Some(json!({"to": "bob@example.com"})),
            404,
            team,
        ),
        row(
            "POST",
            format!("/api/teams/{BAD_TEAM}/members"),
            Some(with.clone()),
            404,
            team,
        ),
        row(
            "DELETE",
            format!("/api/teams/{BAD_TEAM}/members"),
            Some(with),
            404,
            team,
        ),
        row(
            "GET",
            format!("/api/activity?flare={BAD_ID}"),
            None,
            404,
            share,
        ),
        row(
            "GET",
            format!("/api/activity?flare={flare}&since=not-a-cursor"),
            None,
            400,
            "flare::activity::bad_cursor",
        ),
        row(
            "GET",
            format!("/api/activity?flare={flare}&since_last={BAD_CURSOR}"),
            None,
            400,
            "flare::requests::bad_query",
        ),
        row(
            "GET",
            format!("/api/shares/{flare}/responses?before=not-a-cursor"),
            None,
            400,
            "flare::responses::bad_cursor",
        ),
        row(
            "GET",
            format!("/api/comments?flare={BAD_ID}"),
            None,
            404,
            share,
        ),
        row(
            "PATCH",
            format!("/api/comments/{BAD_ID}"),
            Some(json!({"body": "edited"})),
            404,
            "flare::comments::not_found",
        ),
        row(
            "DELETE",
            format!("/api/comments/{BAD_ID}"),
            None,
            404,
            "flare::comments::not_found",
        ),
        row(
            "GET",
            format!("/api/cursors/{BAD_CURSOR}"),
            None,
            400,
            "flare::requests::bad_query",
        ),
        row(
            "PUT",
            format!("/api/cursors/{BAD_CURSOR}"),
            Some(json!({"cursor": "fc1.AAAAAAAAAAE"})),
            400,
            "flare::requests::bad_query",
        ),
        row(
            "DELETE",
            format!("/api/tokens/{BAD_ID}"),
            None,
            404,
            "flare::tokens::not_found",
        ),
        row(
            "PUT",
            format!("/api/seen/{BAD_ID}"),
            Some(json!({"cursor": "fc1.AAAAAAAAAAE", "version": 1})),
            404,
            share,
        ),
    ]
}

/// Sends `row` with `token`, and answers its status and body.
async fn send(
    api: &Api,
    token: &str,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> (u16, crate::harness::body::Json) {
    match body {
        Some(body) => api.json(method, path, Some(token), body.clone()).await,
        None => api.read(method, path, Some(token)).await,
    }
}

#[tokio::test]
async fn every_share_route_refuses_a_malformed_id_with_its_present_code() {
    let api = Api::start_with_domain().await;
    let alice = api.token_for("alice").await;
    let flare = api.share(&alice, "Plan", &[], &[]).await;
    for row in malformed(&flare) {
        let (status, body) = send(&api, &alice, row.method, &row.path, row.body.as_ref()).await;
        assert_eq!(
            (status, code(&body)),
            (row.status, row.code),
            "{} {}: {body}",
            row.method,
            row.path
        );
    }
}

/// Posts a comment on `flare` as `token`, and answers its id.
async fn comment(api: &Api, token: &str, flare: &str, key: &str) -> String {
    let (status, posted) = api
        .json(
            "POST",
            "/api/comments",
            Some(token),
            json!({"flare": flare, "body": "A comment", "key": key}),
        )
        .await;
    assert_eq!(status, 201, "{posted}");
    posted["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn every_share_route_passes_a_well_formed_id_that_names_an_existing_thing() {
    let api = Api::start_with_domain().await;
    let alice = api.token_for("alice").await;
    let flare = api.share(&alice, "Plan", &[], &[]).await;
    let (status, created) = api
        .json(
            "POST",
            "/api/teams",
            Some(&alice),
            json!({"name": "design"}),
        )
        .await;
    assert_eq!(status, 201, "{created}");
    let kept = comment(&api, &alice, &flare, "kept").await;
    let gone = comment(&api, &alice, &flare, "gone").await;
    let spare = api.issued("alice", "spare").await;
    let spare = spare["id"].as_str().unwrap().to_owned();
    let marker = json!({"cursor": "fc1.AAAAAAAAAAE", "version": 1});
    let version = json!({"format": "markdown", "content": "# Plan, again\n"});
    let bob = json!({"with": ["bob@example.com"]});
    let rows: Vec<(&str, String, Option<Value>)> = vec![
        ("GET", format!("/api/shares/{flare}"), None),
        (
            "POST",
            format!("/api/shares/{flare}/versions"),
            Some(version),
        ),
        ("GET", format!("/api/shares/{flare}/responses"), None),
        ("POST", format!("/api/grants/{flare}"), Some(bob.clone())),
        ("GET", format!("/api/grants/{flare}"), None),
        ("DELETE", format!("/api/grants/{flare}"), Some(bob.clone())),
        ("GET", "/api/teams/design".to_owned(), None),
        (
            "POST",
            "/api/teams/design/members".to_owned(),
            Some(bob.clone()),
        ),
        (
            "PUT",
            "/api/teams/design/owner".to_owned(),
            Some(json!({"to": "bob@example.com"})),
        ),
        (
            "GET",
            format!("/api/activity?flare={flare}&since=fc1.AAAAAAAAAAE"),
            None,
        ),
        (
            "PUT",
            "/api/cursors/inbox".to_owned(),
            Some(json!({"cursor": "fc1.AAAAAAAAAAE"})),
        ),
        ("GET", "/api/cursors/inbox".to_owned(), None),
        (
            "GET",
            format!("/api/activity?flare={flare}&since_last=inbox"),
            None,
        ),
        ("GET", format!("/api/comments?flare={flare}"), None),
        (
            "PATCH",
            format!("/api/comments/{kept}"),
            Some(json!({"body": "edited"})),
        ),
        ("DELETE", format!("/api/comments/{gone}"), None),
        ("PUT", format!("/api/seen/{flare}"), Some(marker)),
        ("DELETE", format!("/api/tokens/{spare}"), None),
    ];
    for (method, path, body) in rows {
        let (status, answer) = send(&api, &alice, method, &path, body.as_ref()).await;
        assert!(
            (200..300).contains(&status),
            "{method} {path}: {status} {answer}"
        );
    }
    // Bob now owns the team, so he removes himself and deletes it.
    let bob_token = api.token_for("bob").await;
    let (status, answer) = send(
        &api,
        &bob_token,
        "DELETE",
        "/api/teams/design/members",
        Some(&json!({"with": ["alice@example.com"]})),
    )
    .await;
    assert_eq!(status, 200, "{answer}");
    let (status, answer) = send(&api, &bob_token, "DELETE", "/api/teams/design", None).await;
    assert_eq!(status, 200, "{answer}");
}

/// A version sent as a form with no images, as `flare share` sends one
/// that has images.
fn version_form() -> Vec<u8> {
    let version = json!({"format": "markdown", "content": "# Plan, again\n"});
    format!(
        "--edge\r\nContent-Disposition: form-data; name=\"share\"\r\nContent-Type: application/json\r\n\r\n{version}\r\n--edge--\r\n"
    )
    .into_bytes()
}

#[tokio::test]
async fn a_version_upload_refuses_a_malformed_share_id_as_a_missing_share_and_passes_a_well_formed_one()
 {
    let api = Api::start_with_domain().await;
    let alice = api.token_for("alice").await;
    let flare = api.share(&alice, "Plan", &[], &[]).await;
    for (id, status, expected) in [
        (BAD_ID, 404, "flare::shares::not_found"),
        (flare.as_str(), 201, ""),
    ] {
        let reply = api
            .call("POST", &format!("/api/shares/{id}/versions"), Some(&alice))
            .body("multipart/form-data; boundary=edge", version_form())
            .send()
            .await;
        let body = crate::api::parse(&reply);
        assert_eq!(
            (reply.status, code(&body)),
            (status, expected),
            "{id}: {body}"
        );
    }
}
