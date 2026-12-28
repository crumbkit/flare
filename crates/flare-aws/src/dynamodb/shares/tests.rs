//! A publish reads the share and then writes, so a delete can mark the
//! share in between. This test builds a publish's transaction from a read,
//! marks the share, and then sends what was built, on the DynamoDB
//! stand-in.

use super::{DynamoShareStore, publish_failed};
use crate::dynamodb::Table;
use crate::dynamodb::deletes::DynamoShareDeletes;
use crate::dynamodb::grants::DynamoGrantStore;
use crate::dynamodb::retry::{Sent, Token};
use crate::dynamodb::transact;
use aws_sdk_dynamodb::operation::transact_write_items::TransactWriteItemsError;
use flare_core::{
    DocumentText, Email, Principal, ShareContent, ShareDeletes, ShareError, ShareId, ShareStore,
    ShareStoreError, ShareTitle, ShareVersion, SharedVersion, Shares, Timestamp,
};

fn content() -> ShareContent {
    ShareContent::Document(DocumentText::try_from("# Two\n").unwrap())
}

fn owner() -> Principal {
    let email = Email::try_from("owner@example.com").unwrap();
    Principal::with_email(email.principal_id(), email)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_publish_built_before_the_mark_fails_on_the_share_and_its_owner_entry_and_answers_not_found()
 {
    let table = Table::fresh_on_stand_in().await;
    let store = DynamoShareStore::from_table(table.clone());
    let service = Shares::new(store.clone(), DynamoGrantStore::from_table(table.clone()));
    let id = ShareId::from_random([3; 16]);
    let title = ShareTitle::try_from("Plans").unwrap();
    service
        .create(
            &owner(),
            id.clone(),
            title,
            content(),
            Timestamp::from_secs(1),
        )
        .await
        .unwrap();
    let read = store.get(&id).await.unwrap();
    let second = ShareVersion::try_from(2).unwrap();
    let version = SharedVersion::new(
        id.clone(),
        second,
        content(),
        read.owner().clone(),
        Timestamp::from_secs(2),
    );
    let built = transact::publish(table.name(), &read, &version).unwrap();
    DynamoShareDeletes::from_table(table.clone())
        .mark(&id, Timestamp::from_secs(5))
        .await
        .unwrap();

    let sent = table
        .client()
        .transact_write_items()
        .set_transact_items(Some(built.items.clone()))
        .send()
        .await
        .unwrap_err();
    let Some(TransactWriteItemsError::TransactionCanceledException(cancelled)) =
        sent.as_service_error()
    else {
        panic!("{sent:?}");
    };
    let codes: Vec<Option<&str>> = cancelled
        .cancellation_reasons()
        .iter()
        .map(|reason| reason.code())
        .collect();
    // The share's item, the version, and the owner's list entry.
    assert_eq!(
        codes,
        vec![
            Some("ConditionalCheckFailed"),
            Some("None"),
            Some("ConditionalCheckFailed"),
        ]
    );
    let token = Token::fresh().unwrap();
    let failed = table.transact(&built, &token, "publish").await.unwrap_err();
    assert_eq!(publish_failed::<()>(failed), Sent::Again);

    let publish = service
        .publish(&owner(), &id, content(), Timestamp::from_secs(6))
        .await;
    assert_eq!(publish, Err(ShareError::NotFound));
    assert_eq!(
        store.version(&id, second).await,
        Err(ShareStoreError::NotFound)
    );
    let first = store.version(&id, ShareVersion::first()).await;
    assert_eq!(first, Err(ShareStoreError::NotFound));
}
