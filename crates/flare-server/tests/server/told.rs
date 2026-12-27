//! What the harness prints for a failure message. CI's logs are public, so a
//! failure message names a cookie, a request or a reply without any value
//! that a run generates, such as a session, a sign-in state or a code.

use crate::harness::{Call, cookies_told, parse};

#[test]
fn a_failure_message_names_each_cookie_and_its_fixed_attributes_and_no_value() {
    let told = cookies_told(&[
        "__Host-flare_session=5e5e5e; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=600",
        "__Host-flare_oidc_state=; Max-Age=0",
    ]);
    assert_eq!(
        told,
        "__Host-flare_session; Path; Secure; HttpOnly; SameSite=Lax; Max-Age=600 \
         | __Host-flare_oidc_state; Max-Age=0"
    );
}

#[test]
fn a_failure_message_prints_no_value_of_a_cookie_without_a_name_or_with_a_quoted_semicolon() {
    let told = cookies_told(&[
        "5e5e5e",
        "5e5e5e; Path=/",
        "s=\"5e5e;5e5e\"",
        "s=1; Path=/5e5e5e; Domain=5e5e5e.example; SameSite=5e5e5e; Max-Age=5e5e5e; 5e5e5e",
    ]);
    assert!(!told.contains("5e5e"), "the message holds a value");
    assert_eq!(
        told,
        "a cookie without a name | a cookie without a name; Path \
         | s; an unknown attribute \
         | s; Path; Domain; SameSite; Max-Age; an unknown attribute"
    );
}

#[test]
fn a_failure_message_names_a_request_by_its_method_and_path_without_its_query_or_fragment() {
    let call = Call::new(
        1,
        "GET",
        "/launch?code=5e5e5e#5e5e5e",
        "localhost",
        "http://localhost",
    );
    assert_eq!(call.told(), "GET /launch");
    let fragment = Call::new(1, "GET", "/pages/a#5e5e5e", "localhost", "http://localhost");
    assert_eq!(fragment.told(), "GET /pages/a");
}

#[test]
fn a_reply_without_a_header_end_fails_with_its_length_and_no_header_or_body() {
    let failed = std::panic::catch_unwind(|| {
        parse(b"HTTP/1.1 200 OK\r\nSet-Cookie: __Host-flare_session=5e5e5e\r\n")
    })
    .unwrap_err();
    let message = failed
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| failed.downcast_ref::<&str>().map(|text| (*text).to_owned()))
        .unwrap();
    assert!(
        !message.contains("5e5e"),
        "the message holds the reply's value"
    );
    assert_eq!(message, "the reply of 58 bytes has no end of its headers");
}

#[test]
fn a_reply_with_a_header_end_parses_its_status_and_headers() {
    let reply = parse(b"HTTP/1.1 204 No Content\r\nX-A: b\r\n\r\n");
    assert_eq!(reply.status, 204);
    assert_eq!(reply.header("x-a"), Some("b"));
}

#[test]
fn a_reply_in_a_failure_message_prints_its_length_and_code_and_not_its_text() {
    let problem =
        crate::harness::body::Body::new(r#"{"code":"share_not_found","detail":"5e5e5e"}"#.into());
    let html = crate::harness::body::Body::new("<p>5e5e5e</p>".into());
    for told in [format!("{problem}"), format!("{problem:?}")] {
        assert_eq!(
            told,
            "a body of 44 bytes with the problem code share_not_found"
        );
    }
    for told in [format!("{html}"), format!("{html:?}")] {
        assert_eq!(told, "a body of 13 bytes");
    }
    assert!(problem.contains("5e5e5e"), "the test reads the body's text");
}

#[test]
fn a_parsed_reply_in_a_failure_message_prints_its_shape_and_code_and_not_its_values() {
    use crate::harness::body::Json;
    let problem = Json::parse(r#"{"code":"share_not_found","detail":"5e5e5e"}"#);
    let issued = Json::parse(r#"{"token":"flare_5e5e5e","id":"t1","label":"5e5e5e"}"#);
    let list = Json::parse(r#"[{"title":"5e5e5e"}]"#);
    let text = Json::parse("<p>5e5e5e</p>");
    for (json, words) in [
        (
            &problem,
            "a JSON object of 2 keys with the problem code share_not_found",
        ),
        (&issued, "a JSON object of 3 keys"),
        (&list, "a JSON list of 1 items"),
        (&text, "no JSON body"),
    ] {
        assert_eq!(format!("{json}"), words);
        assert_eq!(format!("{json:?}"), words);
    }
    assert_eq!(issued["token"], "flare_5e5e5e", "the test reads the values");
    assert!(
        issued.text().contains("flare_5e5e5e"),
        "the text holds the token"
    );
    assert_eq!(list, serde_json::json!([{"title": "5e5e5e"}]));
}
