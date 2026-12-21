use super::{Table, failure};
use crate::dynamodb::cancel::{Classified, classify};
use crate::dynamodb::retry::{Resend, Token};
use crate::dynamodb::transact::Transaction;
use aws_sdk_dynamodb::error::{ConnectorError, SdkError};

/// How long the loop waits after `error`, whose outcome must be unknown.
fn resend(error: SdkError<super::TransactWriteItemsError>) -> Resend {
    match classify(&[], failure(&error)) {
        Classified::Unknown(resend) => resend,
        other => panic!("{error:?} is read as {other:?}"),
    }
}

#[test]
fn a_send_that_runs_into_a_timeout_is_unknown_and_waits_the_gap() {
    assert_eq!(resend(SdkError::timeout_error("x")), Resend::AfterGap);
    let connecting = ConnectorError::timeout("x".into());
    assert_eq!(
        resend(SdkError::dispatch_failure(connecting)),
        Resend::AfterGap
    );
}

#[test]
fn a_failed_connection_is_unknown_and_is_sent_again_soon() {
    let failed = ConnectorError::io("x".into());
    assert_eq!(resend(SdkError::dispatch_failure(failed)), Resend::Soon);
}

#[test]
fn a_failure_that_the_library_does_not_name_is_unknown_and_waits_the_gap() {
    for unnamed in [
        ConnectorError::other("connection closed".into(), None),
        ConnectorError::user("x".into()),
    ] {
        assert_eq!(
            resend(SdkError::dispatch_failure(unnamed)),
            Resend::AfterGap
        );
    }
}

#[tokio::test]
async fn a_connection_that_is_refused_is_unknown_and_is_sent_again_soon() {
    let transaction = Transaction {
        items: Vec::new(),
        roles: Vec::new(),
    };
    let token = Token::fresh().unwrap();
    let sent = Table::unreachable()
        .transact(&transaction, &token, "test")
        .await;
    assert_eq!(sent, Err(Classified::Unknown(Resend::Soon)));
}

mod answers;

#[test]
fn table_and_bucket_cannot_be_swapped() {
    // The table takes a table name and the bucket a bucket name, so passing
    // one for the other does not compile.
    use crate::config::{BucketName, TableName};
    use crate::dynamodb::retry::Policy;
    use crate::dynamodb::{DynamoClient, Faults};
    use crate::s3::{Bucket, S3Client};
    let _: fn(DynamoClient, TableName, Policy, Faults) -> Table = Table::new;
    let _: fn(S3Client, BucketName, Policy, Faults) -> Bucket = Bucket::new;
}
