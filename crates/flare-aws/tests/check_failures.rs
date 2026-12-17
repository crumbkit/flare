//! `Stores::check` names the store that could not be read and how its call
//! failed: the AWS error code, the HTTP status, or that no answer came.
//! These tests answer from a fake server on a local port, and need no
//! stand-in.
#![cfg(test)]

use flare_aws::{BucketName, CallFailure, CheckError, EndpointUrl, Endpoints, Fault, HostedConfig};
use flare_aws::{Region, Stores, TableName};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};

/// A DescribeTable answer for a table with the string keys `pk` and `sk`.
const TABLE: &str = r#"{"Table":{"TableName":"t","TableStatus":"ACTIVE","KeySchema":[{"AttributeName":"pk","KeyType":"HASH"},{"AttributeName":"sk","KeyType":"RANGE"}],"AttributeDefinitions":[{"AttributeName":"pk","AttributeType":"S"},{"AttributeName":"sk","AttributeType":"S"}]}}"#;

/// A DynamoDB refusal with the error code `AccessDeniedException`.
const DENIED: &str =
    r#"{"__type":"com.amazon.coral.service#AccessDeniedException","message":"not allowed"}"#;

/// The URL of a fake server that answers every request with `status`,
/// `headers` and `body`, until the test ends.
fn answering(status: u16, headers: &'static str, body: &'static str) -> EndpointUrl {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "the fake server's thread answers until the test process ends"
    )]
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            answer(stream, status, headers, body);
        }
    });
    EndpointUrl::try_from(format!("http://{address}").as_str()).unwrap()
}

/// Reads one request from `stream` and writes the answer.
fn answer(stream: TcpStream, status: u16, headers: &str, body: &str) {
    let mut reader = BufReader::new(stream);
    let mut length = 0_usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    let mut request = vec![0; length];
    let _ = reader.read_exact(&mut request);
    let mut stream = reader.into_inner();
    let _ = write!(
        stream,
        "HTTP/1.1 {status} X\r\n{headers}content-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
}

/// The URL of a local port where nothing listens.
fn closed() -> EndpointUrl {
    let address = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    EndpointUrl::try_from(format!("http://{address}").as_str()).unwrap()
}

fn config() -> HostedConfig {
    HostedConfig::new(
        Region::try_from("us-east-1").unwrap(),
        TableName::try_from("flare-check").unwrap(),
        BucketName::try_from("flare-check").unwrap(),
    )
}

async fn check(dynamodb: EndpointUrl, s3: EndpointUrl) -> Result<(), CheckError> {
    Stores::connect_at(&config(), &Endpoints::new(dynamodb, s3))
        .check()
        .await
}

/// The fake DynamoDB that describes a table with the keys flare needs.
fn good_table() -> EndpointUrl {
    answering(200, "content-type: application/x-amz-json-1.0\r\n", TABLE)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_table_is_named_with_the_aws_error_code() {
    let refusing = answering(400, "content-type: application/x-amz-json-1.0\r\n", DENIED);
    let failed = check(refusing, closed()).await.unwrap_err();
    assert!(
        matches!(
            &failed,
            CheckError::TableUnavailable(CallFailure::Code(code))
                if code.as_str() == "AccessDeniedException"
        ),
        "{failed:?}"
    );
    let message = failed.to_string();
    assert!(message.contains("DynamoDB table"), "{message}");
    assert!(message.contains("AccessDeniedException"), "{message}");
    assert!(!message.contains("not allowed"), "{message}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_table_that_gives_no_answer_is_named_with_no_answer() {
    let failed = check(closed(), closed()).await.unwrap_err();
    assert_eq!(failed, CheckError::TableUnavailable(CallFailure::NoAnswer));
    assert!(failed.to_string().contains("no answer came"), "{failed}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_bucket_is_named_with_the_http_status() {
    let failed = check(good_table(), answering(403, "", ""))
        .await
        .unwrap_err();
    assert_eq!(
        failed,
        CheckError::BucketUnavailable(CallFailure::Status(403))
    );
    let message = failed.to_string();
    assert!(message.contains("S3 bucket"), "{message}");
    assert!(message.contains("403"), "{message}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bucket_that_gives_no_answer_is_named_with_no_answer() {
    let failed = check(good_table(), closed()).await.unwrap_err();
    assert_eq!(failed, CheckError::BucketUnavailable(CallFailure::NoAnswer));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_error_code_with_other_characters_is_not_printed() {
    let odd = r#"{"__type":"Denied\u001b[31m","message":"x"}"#;
    let refusing = answering(400, "content-type: application/x-amz-json-1.0\r\n", odd);
    let failed = check(refusing, closed()).await.unwrap_err();
    assert_eq!(
        failed,
        CheckError::TableUnavailable(CallFailure::Status(400))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_without_credentials_is_named_with_the_usual_cause_credentials() {
    let stores = Stores::connect_at_with_fault(
        &config(),
        &Endpoints::new(good_table(), closed()),
        Fault::NoCredentials,
    );
    let failed = stores.check().await.unwrap_err();
    assert_eq!(
        failed,
        CheckError::TableUnavailable(CallFailure::DispatchFailed)
    );
    let message = failed.to_string();
    assert!(message.contains("DynamoDB table"), "{message}");
    assert!(message.contains("credentials"), "{message}");
}
