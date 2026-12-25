//! Unit tests of the form body a share with images is sent as, and of the
//! limit on the size of an answer.

use super::{Api, MAX_ANSWER, boundary, form};
use crate::origin::ServerOrigin;
use crate::sharing::{LocalPart, Part};
use crumbkit::Failure as _;
use reqwest::Method;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

fn image(path: &str, bytes: &[u8]) -> LocalPart {
    LocalPart {
        part: Part::Image,
        path: path.to_owned(),
        bytes: bytes.to_vec(),
    }
}

#[test]
fn a_form_holds_the_share_part_then_one_image_part_per_image_named_by_its_path() {
    let images = [image("img/a.png", b"AAA"), image("b.png", b"")];
    let body = form("flare-form-0", br#"{"title":"Notes"}"#, &images);
    let expected = concat!(
        "--flare-form-0\r\nContent-Disposition: form-data; name=\"share\"\r\nContent-Type: application/json\r\n\r\n",
        r#"{"title":"Notes"}"#,
        "\r\n--flare-form-0\r\nContent-Disposition: form-data; name=\"image\"; filename=\"img/a.png\"\r\nContent-Type: application/octet-stream\r\n\r\nAAA",
        "\r\n--flare-form-0\r\nContent-Disposition: form-data; name=\"image\"; filename=\"b.png\"\r\nContent-Type: application/octet-stream\r\n\r\n",
        "\r\n--flare-form-0--\r\n",
    );
    assert_eq!(String::from_utf8(body).unwrap(), expected);
}

#[test]
fn a_filename_escapes_its_quotes_and_backslashes() {
    let body = form("b", b"{}", &[image("a\"b\\c.png", b"")]);
    let text = String::from_utf8(body).unwrap();
    assert!(text.contains(r#"filename="a\"b\\c.png""#), "{text}");
}

#[test]
fn the_boundary_is_one_that_no_part_holds() {
    let first = boundary(b"{}", &[image("a.png", b"plain")]);
    assert_eq!(first, "flare-form-0000000000000000");
    let holding = format!("x{first}y");
    let second = boundary(b"{}", &[image("a.png", holding.as_bytes())]);
    assert_eq!(second, "flare-form-0000000000000001");
    let in_share = boundary(holding.as_bytes(), &[]);
    assert_eq!(in_share, "flare-form-0000000000000001");
}

#[test]
fn an_html_file_is_the_part_named_html_with_the_content_type_text_html() {
    let file = LocalPart {
        part: Part::Html,
        path: "plan.html".to_owned(),
        bytes: b"<p>x</p>".to_vec(),
    };
    let body = String::from_utf8(form("b", b"{}", &[file])).unwrap();
    assert!(
        body.contains(
            "name=\"html\"; filename=\"plan.html\"\r\nContent-Type: text/html\r\n\r\n<p>x</p>"
        ),
        "{body}"
    );
}

/// A JSON object of exactly `length` bytes.
fn json_of(length: usize) -> Vec<u8> {
    let mut body = br#"{"pad":""#.to_vec();
    body.resize(length - 2, b'a');
    body.extend_from_slice(br#""}"#);
    body
}

/// Answers one request on `listener` with 200 and `body`, after reading
/// the request's head.
async fn answer_once(listener: tokio::net::TcpListener, body: &[u8]) {
    let (mut stream, _) = listener.accept().await.unwrap();
    let mut head = Vec::new();
    let mut byte = [0_u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).await.unwrap();
        head.push(byte[0]);
    }
    let start = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(start.as_bytes()).await.unwrap();
    // A client that stops reading closes the connection, which ends this
    // write with an error that the test does not need.
    let _ = stream.write_all(body).await;
}

/// What `Api::send` gives for an answer of `body`.
async fn sent(body: Vec<u8>) -> Result<Option<serde_json::Value>, crate::codes::Failed> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin =
        ServerOrigin::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    let api = Api::new(&origin, None).unwrap();
    let (answer, ()) = tokio::join!(
        api.send::<serde_json::Value>(Method::GET, "/api/shares", None::<&()>),
        answer_once(listener, &body),
    );
    answer
}

#[tokio::test]
async fn an_answer_longer_than_8_mib_is_refused_as_a_bad_answer() {
    let refused = sent(json_of(MAX_ANSWER + 1)).await.unwrap_err();
    assert_eq!(refused.code().as_str(), "flare::network::bad_answer");
    assert!(
        refused
            .to_string()
            .ends_with("the answer is longer than 8 MiB"),
        "{refused}"
    );
}

#[tokio::test]
async fn an_answer_of_exactly_8_mib_parses() {
    let answer = sent(json_of(MAX_ANSWER)).await.unwrap().unwrap();
    assert_eq!(answer["pad"].as_str().unwrap().len(), MAX_ANSWER - 10);
}

/// The largest answer the share API sends is a share opened at the longest
/// document whose every character JSON escapes as six bytes, with the
/// longest title of quotes; the limit is above it.
#[test]
fn the_largest_opened_share_fits_within_the_answer_limit() {
    let opened = flare_contract::OpenedShare {
        share: flare_contract::ShareSummary {
            id: "0".repeat(32),
            title: "\"".repeat(flare_core::MAX_TITLE),
            format: flare_contract::Format::Markdown,
            owner: "\u{1}".repeat(320),
            role: flare_contract::Role::Owner,
            version: u32::MAX,
            created: "2026-12-25T00:00:00Z".to_owned(),
            comments: Some(u32::MAX),
        },
        version: u32::MAX,
        content: "\u{1}".repeat(flare_core::MAX_DOCUMENT),
    };
    let length = serde_json::to_vec(&opened).unwrap().len();
    assert!(length > 6 * flare_core::MAX_DOCUMENT, "{length}");
    assert!(length < MAX_ANSWER, "{length}");
}
