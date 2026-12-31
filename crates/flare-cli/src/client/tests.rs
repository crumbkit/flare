//! Unit tests of the form body a share with images is sent as, and of the
//! limit on the size of an answer.

use super::{Api, MAX_ANSWER, MIB, boundary, form, longer_than};
use crate::origin::ServerOrigin;
use crate::sharing::LocalPart;
use crumbkit::Failure as _;
use flare_core::ImagePath;
use reqwest::Method;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

fn image(path: &str, bytes: &[u8]) -> LocalPart {
    LocalPart::Image {
        path: ImagePath::try_from(path).unwrap(),
        bytes: bytes.to_vec(),
    }
}

fn html(name: &str, bytes: &[u8]) -> LocalPart {
    LocalPart::Html {
        name: name.to_owned(),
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
    let body = form(
        "b",
        b"{}",
        &[image("a\"b.png", b""), html("a\"b\\c.html", b"")],
    );
    let text = String::from_utf8(body).unwrap();
    assert!(text.contains(r#"filename="a\"b.png""#), "{text}");
    assert!(text.contains(r#"filename="a\"b\\c.html""#), "{text}");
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
    let body = String::from_utf8(form("b", b"{}", &[html("plan.html", b"<p>x</p>")])).unwrap();
    assert!(
        body.contains(
            "name=\"html\"; filename=\"plan.html\"\r\nContent-Type: text/html\r\n\r\n<p>x</p>"
        ),
        "{body}"
    );
}

#[test]
fn the_form_names_an_html_part_by_its_file_name_and_an_image_by_its_path() {
    let parts = [html("plan.html", b"H"), image("img/a.png", b"I")];
    let body = String::from_utf8(form("b", b"{}", &parts)).unwrap();
    assert!(
        body.contains("name=\"html\"; filename=\"plan.html\"\r\nContent-Type: text/html\r\n\r\nH"),
        "{body}"
    );
    assert!(
        body.contains("name=\"image\"; filename=\"img/a.png\"\r\nContent-Type: application/octet-stream\r\n\r\nI"),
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

/// How the test server frames an answer's body.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Framing {
    /// A `content-length` header that names the body's length.
    Length,
    /// `transfer-encoding: chunked`, in chunks of 100 bytes, with no
    /// `content-length`.
    Chunked,
}

/// Answers one request on `listener` with 200 and `body` framed as
/// `framing`, after reading the request's head.
async fn answer_once(listener: tokio::net::TcpListener, body: &[u8], framing: Framing) {
    let (mut stream, _) = listener.accept().await.unwrap();
    let mut head = Vec::new();
    let mut byte = [0_u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).await.unwrap();
        head.push(byte[0]);
    }
    let length = match framing {
        Framing::Length => format!("content-length: {}", body.len()),
        Framing::Chunked => "transfer-encoding: chunked".to_owned(),
    };
    let start = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n{length}\r\nconnection: close\r\n\r\n"
    );
    stream.write_all(start.as_bytes()).await.unwrap();
    // A client that stops reading closes the connection, which ends these
    // writes with an error that the test does not need.
    match framing {
        Framing::Length => {
            let _ = stream.write_all(body).await;
        }
        Framing::Chunked => {
            for chunk in body.chunks(100) {
                let mut framed = format!("{:x}\r\n", chunk.len()).into_bytes();
                framed.extend_from_slice(chunk);
                framed.extend_from_slice(b"\r\n");
                if stream.write_all(&framed).await.is_err() {
                    return;
                }
            }
            let _ = stream.write_all(b"0\r\n\r\n").await;
        }
    }
}

/// What `Api::send` gives for an answer of `body`.
async fn sent(body: Vec<u8>) -> Result<Option<serde_json::Value>, crate::codes::Failed> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin =
        ServerOrigin::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    let api = Api::new(&origin, None).unwrap();
    let (answer, ()) = tokio::join!(
        api.send::<serde_json::Value>(Method::GET, "/api/shares", None::<&()>),
        answer_once(listener, &body, Framing::Length),
    );
    answer
}

/// What `Api::body` reads of an answer of `body`, framed as `framing`,
/// when it reads at most `most` bytes.
async fn read(
    body: Vec<u8>,
    most: usize,
    framing: Framing,
) -> Result<Vec<u8>, crate::codes::Failed> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin =
        ServerOrigin::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    let api = Api::new(&origin, None).unwrap();
    let fetch = async {
        let reply = api
            .request(Method::GET, "/api/shares")
            .send()
            .await
            .unwrap();
        // A chunked answer declares no length, so only the count of the
        // bytes read can refuse it.
        assert_eq!(reply.content_length().is_some(), framing == Framing::Length);
        let status = reply.status();
        api.body(status, reply, most).await
    };
    let (read, ()) = tokio::join!(fetch, answer_once(listener, &body, framing));
    read
}

#[tokio::test]
async fn an_answer_one_byte_over_the_limit_is_refused_as_a_bad_answer() {
    let refused = read(json_of(1_001), 1_000, Framing::Length)
        .await
        .unwrap_err();
    assert_eq!(refused.code().as_str(), "flare::network::bad_answer");
    assert!(
        refused
            .to_string()
            .ends_with("the answer is longer than 1000 bytes"),
        "{refused}"
    );
}

#[tokio::test]
async fn an_answer_of_exactly_the_limit_is_read_whole() {
    let bytes = read(json_of(1_000), 1_000, Framing::Length).await.unwrap();
    assert_eq!(bytes, json_of(1_000));
}

/// A chunked answer has no length to check before it is read, so the
/// count of the bytes read refuses it at the chunk that passes the limit.
#[tokio::test]
async fn a_chunked_answer_one_byte_over_the_limit_is_refused_as_a_bad_answer() {
    let refused = read(json_of(1_001), 1_000, Framing::Chunked)
        .await
        .unwrap_err();
    assert_eq!(refused.code().as_str(), "flare::network::bad_answer");
    assert!(
        refused
            .to_string()
            .ends_with("the answer is longer than 1000 bytes"),
        "{refused}"
    );
}

#[tokio::test]
async fn a_chunked_answer_of_exactly_the_limit_is_read_whole() {
    let bytes = read(json_of(1_000), 1_000, Framing::Chunked).await.unwrap();
    assert_eq!(bytes, json_of(1_000));
}

#[tokio::test]
async fn an_answer_within_the_limit_parses() {
    let answer = sent(json_of(1_000)).await.unwrap().unwrap();
    assert_eq!(answer["pad"].as_str().unwrap().len(), 990);
}

#[test]
fn the_refusal_names_the_limit_it_was_built_from() {
    assert_eq!(longer_than(MAX_ANSWER), "the answer is longer than 80 MiB");
    assert_eq!(longer_than(3 * MIB), "the answer is longer than 3 MiB");
    assert_eq!(
        longer_than(MIB + 1),
        "the answer is longer than 1048577 bytes"
    );
}

/// The longest answer of `GET /api/comments` is a thread of
/// `MAX_COMMENTS_PER_FLARE` comments and replies, each with the longest
/// body, quote and context in four-byte characters and the longest author
/// of quotes, which JSON writes as two bytes each; the limit is above it.
#[test]
fn the_answer_limit_is_above_the_largest_thread() {
    let wide = |count: usize| "\u{1F600}".repeat(count);
    let id = "f".repeat(64);
    let at = "2026-12-25T00:00:00.000000000Z".to_owned();
    let comment = flare_contract::Comment {
        id: id.clone(),
        flare: id.clone(),
        by: "\"".repeat(256),
        at: at.clone(),
        edited: Some(at.clone()),
        body: Some(wide(flare_core::MAX_COMMENT_CHARS)),
        anchor: Some(flare_contract::Anchor {
            quote: wide(flare_core::MAX_QUOTE_CHARS),
            prefix: wide(flare_core::MAX_CONTEXT_CHARS),
            suffix: wide(flare_core::MAX_CONTEXT_CHARS),
            version: u32::MAX,
        }),
        replies: Vec::new(),
    };
    let reply = flare_contract::Reply {
        id: id.clone(),
        flare: id.clone(),
        parent: id.clone(),
        by: "\"".repeat(256),
        at: at.clone(),
        edited: Some(at),
        body: Some(wide(flare_core::MAX_COMMENT_CHARS)),
    };
    let item = serde_json::to_vec(&comment)
        .unwrap()
        .len()
        .max(serde_json::to_vec(&reply).unwrap().len());
    let empty = flare_contract::CommentThread {
        flare: id,
        items: Vec::new(),
    };
    // Each item is followed by at most one comma, or by the brackets that
    // hold a comment's replies.
    let largest = (item + 16) * flare_core::MAX_COMMENTS_PER_FLARE
        + serde_json::to_vec(&empty).unwrap().len();
    assert!(item > 4 * flare_core::MAX_COMMENT_CHARS, "{item}");
    assert!(largest < MAX_ANSWER, "{largest}");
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
