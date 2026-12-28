//! A write whose answer is lost after it was applied answers success once
//! a consistent read finds it, and a write that never arrived answers
//! unavailable and leaves nothing behind.
//!
//! `Fault::LoseEveryAnswer` sends each request and then reports its answer
//! as lost, as a timeout after the send would. `Fault::DropEveryRequest`
//! reports the same without sending. Both stores run with a short deadline.
//! `Fault::FailFirstPutAttempts` lets a put's first attempt reach S3 and
//! turns its answer into a 500 inside the SDK, so the SDK's own retry
//! resends the put and meets the stored object.
#![cfg(test)]
#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "BASE-5: test code"))]

#[path = "support/stand_in.rs"]
#[expect(
    clippy::missing_panics_doc,
    reason = "the stand-in support is test support: it panics on a broken fixture"
)]
pub mod stand_in;

#[path = "support/created.rs"]
pub mod created;

use flare_aws::{Fault, HostedConfig, Stores};
use flare_core::contract::token_store::spent_code;
use flare_core::{
    Digest, DocumentText, Email, FileBytes, FileId, FileStore, FileStoreError, GrantStore,
    LoginCode, MediaType, NewFile, NewLink, NewToken, Person, Position, Principal, Reader,
    ResponseStore, ResponseStoreError, Role, ShareContent, ShareError, ShareId, ShareStore,
    ShareStoreError, ShareTitle, ShareVersion, Shares, Timestamp, TokenId, TokenLabel, TokenStore,
    TokenStoreError, UsedCode,
};
use stand_in::{endpoints, fresh_config, s3_client};

fn person(address: &str) -> (Principal, Person) {
    let email = Email::try_from(address).unwrap();
    (
        Principal::with_email(email.principal_id(), email.clone()),
        Person::Email(email),
    )
}

fn document(text: &str) -> ShareContent {
    ShareContent::Document(DocumentText::try_from(text).unwrap())
}

fn title() -> ShareTitle {
    ShareTitle::try_from("Plans").unwrap()
}

/// A store with no fault and one with `fault`, on the same new table and
/// bucket.
async fn pair(fault: Fault) -> (HostedConfig, Stores, Stores) {
    let config = fresh_config().await;
    let healthy = Stores::connect_at(&config, &endpoints());
    let faulty = Stores::connect_at_with_fault(&config, &endpoints(), fault);
    (config, healthy, faulty)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_create_and_a_publish_whose_answers_are_lost_answer_success() {
    let (_, healthy, faulty) = pair(Fault::LoseEveryAnswer).await;
    let shares = Shares::new(faulty.shares, faulty.grants);
    let (owner, _) = person("owner@x.com");
    let id = ShareId::from_random([1; 16]);
    let created = shares
        .create(
            &owner,
            id.clone(),
            title(),
            document("# One\n"),
            Timestamp::from_secs(5),
        )
        .await;
    assert!(created.is_ok(), "{created:?}");
    let published = shares
        .publish(&owner, &id, document("# Two\n"), Timestamp::from_secs(6))
        .await;
    let second = ShareVersion::try_from(2).unwrap();
    assert_eq!(published, Ok(second));
    let read = healthy.shares.get(&id).await.unwrap();
    assert_eq!(read.latest(), second);
    let version = healthy.shares.version(&id, second).await.unwrap();
    assert_eq!(version.content(), &document("# Two\n"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_grant_and_a_revoke_whose_answers_are_lost_answer_success() {
    let (config, healthy, faulty) = pair(Fault::LoseEveryAnswer).await;
    let (owner, _) = person("owner@x.com");
    let (_, bob) = person("bob@x.com");
    let id = ShareId::from_random([2; 16]);
    Shares::new(healthy.shares, healthy.grants)
        .create(
            &owner,
            id.clone(),
            title(),
            document("# One\n"),
            Timestamp::from_secs(5),
        )
        .await
        .unwrap();
    let shares = Shares::new(faulty.shares, faulty.grants);
    let reader = Stores::connect_at(&config, &endpoints());
    let granted = shares
        .grant(&owner, &id, &bob, Role::Reader, Timestamp::from_secs(6))
        .await;
    assert!(granted.is_ok(), "{granted:?}");
    let held = reader
        .grants
        .get(&id, &Reader::Person(bob.principal_id()))
        .await
        .unwrap();
    assert_eq!(held.map(|grant| grant.role()), Some(Role::Reader));
    let revoked = shares.revoke(&owner, &id, &bob).await;
    assert_eq!(revoked, Ok(()));
    assert_eq!(
        reader
            .grants
            .get(&id, &Reader::Person(bob.principal_id()))
            .await,
        Ok(None)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_grant_answer_is_settled_by_the_grants_rev_and_leaves_one_grant() {
    let (config, healthy, faulty) = pair(Fault::LoseEveryAnswer).await;
    let (owner, _) = person("owner@x.com");
    let (_, bob) = person("bob@x.com");
    let id = ShareId::from_random([3; 16]);
    Shares::new(healthy.shares, healthy.grants)
        .create(
            &owner,
            id.clone(),
            title(),
            document("# One\n"),
            Timestamp::from_secs(5),
        )
        .await
        .unwrap();
    Shares::new(faulty.shares, faulty.grants)
        .grant(&owner, &id, &bob, Role::Admin, Timestamp::from_secs(6))
        .await
        .unwrap();
    let reader = Stores::connect_at(&config, &endpoints());
    let grants = reader.grants.of_share(&id).await.unwrap();
    assert_eq!(grants.len(), 1);
    assert_eq!(grants[0].role(), Role::Admin);
    let listed = reader
        .grants
        .granted_to(&Reader::Person(bob.principal_id()))
        .await
        .unwrap();
    assert_eq!(listed.items().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_put_whose_answer_is_lost_answers_success() {
    let (_, healthy, faulty) = pair(Fault::LoseEveryAnswer).await;
    let file = NewFile::new(
        ShareId::from_random([4; 16]),
        FileId::from_random([5; 16]),
        MediaType::try_from("image/png").unwrap(),
        FileBytes::try_from(b"picture".to_vec()).unwrap(),
    );
    assert_eq!(faulty.files.put(file.clone()).await, Ok(()));
    let read = healthy.files.get(file.share(), file.id()).await.unwrap();
    assert_eq!(read.bytes(), file.bytes());
}

#[tokio::test(flavor = "multi_thread")]
async fn writes_that_never_arrive_answer_unavailable_and_write_nothing() {
    let (_, healthy, faulty) = pair(Fault::DropEveryRequest).await;
    let (owner, _) = person("owner@x.com");
    let (_, bob) = person("bob@x.com");
    let id = ShareId::from_random([6; 16]);
    let dropping = Shares::new(faulty.shares, faulty.grants);
    let created = dropping
        .create(
            &owner,
            id.clone(),
            title(),
            document("# One\n"),
            Timestamp::from_secs(5),
        )
        .await;
    assert_eq!(created, Err(ShareError::Unavailable));
    assert_eq!(
        healthy.shares.get(&id).await,
        Err(ShareStoreError::NotFound)
    );

    let working = Shares::new(healthy.shares, healthy.grants);
    working
        .create(
            &owner,
            id.clone(),
            title(),
            document("# One\n"),
            Timestamp::from_secs(5),
        )
        .await
        .unwrap();
    working
        .grant(&owner, &id, &bob, Role::Reader, Timestamp::from_secs(6))
        .await
        .unwrap();
    let published = dropping
        .publish(&owner, &id, document("# Two\n"), Timestamp::from_secs(7))
        .await;
    assert_eq!(published, Err(ShareError::Unavailable));
    let granted = dropping
        .grant(&owner, &id, &bob, Role::Admin, Timestamp::from_secs(8))
        .await;
    assert_eq!(granted, Err(ShareError::Unavailable));
    let revoked = dropping.revoke(&owner, &id, &bob).await;
    assert_eq!(revoked, Err(ShareError::Unavailable));
    let opened = working.open(&owner, &id, None).await.unwrap();
    assert_eq!(opened.share.latest(), ShareVersion::first());
    let grants = working.grants(&owner, &id).await.unwrap();
    assert_eq!(grants.len(), 1);
    assert_eq!(grants[0].role(), Role::Reader);

    let file = NewFile::new(
        id.clone(),
        FileId::from_random([7; 16]),
        MediaType::try_from("image/png").unwrap(),
        FileBytes::try_from(b"picture".to_vec()).unwrap(),
    );
    assert_eq!(
        faulty.files.put(file.clone()).await,
        Err(FileStoreError::Unavailable)
    );
}

fn picture(share: u8, id: u8) -> NewFile {
    NewFile::new(
        ShareId::from_random([share; 16]),
        FileId::from_random([id; 16]),
        MediaType::try_from("image/png").unwrap(),
        FileBytes::try_from(b"picture".to_vec()).unwrap(),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn a_put_that_the_sdk_resends_after_storing_it_answers_success() {
    let (_, healthy, faulty) = pair(Fault::FailFirstPutAttempts).await;
    let file = picture(8, 9);
    assert_eq!(faulty.files.put(file.clone()).await, Ok(()));
    let read = healthy.files.get(file.share(), file.id()).await.unwrap();
    assert_eq!(read.bytes(), file.bytes());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_put_that_the_sdk_resends_onto_another_object_answers_id_taken() {
    let (config, healthy, faulty) = pair(Fault::FailFirstPutAttempts).await;
    let file = picture(10, 11);
    let key = format!("files/{}/{}", "0a".repeat(16), "0b".repeat(16));
    s3_client()
        .put_object()
        .bucket(config.bucket().as_str())
        .key(&key)
        .content_type("image/png")
        .body(b"another picture".to_vec().into())
        .send()
        .await
        .unwrap();
    assert_eq!(
        faulty.files.put(file.clone()).await,
        Err(FileStoreError::IdTaken)
    );
    let read = healthy.files.get(file.share(), file.id()).await.unwrap();
    assert_eq!(read.bytes().as_bytes(), b"another picture");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_revoke_by_an_admin_whose_role_ends_meanwhile_does_not_answer_success() {
    let (config, healthy, faulty) = pair(Fault::DropEveryRequest).await;
    let (owner, _) = person("owner@x.com");
    let (admin, admin_email) = person("admin@x.com");
    let (_, bob) = person("bob@x.com");
    let id = ShareId::from_random([12; 16]);
    let working = Shares::new(healthy.shares, healthy.grants);
    working
        .create(
            &owner,
            id.clone(),
            title(),
            document("# One\n"),
            Timestamp::from_secs(5),
        )
        .await
        .unwrap();
    working
        .grant(
            &owner,
            &id,
            &admin_email,
            Role::Admin,
            Timestamp::from_secs(6),
        )
        .await
        .unwrap();
    working
        .grant(&owner, &id, &bob, Role::Reader, Timestamp::from_secs(7))
        .await
        .unwrap();
    let dropping = Shares::new(faulty.shares, faulty.grants);
    let (revoked, ()) = tokio::join!(dropping.revoke(&admin, &id, &bob), async {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        working.revoke(&owner, &id, &admin_email).await.unwrap();
        working.revoke(&owner, &id, &bob).await.unwrap();
    });
    assert_eq!(revoked, Err(ShareError::Unavailable));
    let reader = Stores::connect_at(&config, &endpoints());
    assert_eq!(
        reader
            .grants
            .get(&id, &Reader::Person(bob.principal_id()))
            .await,
        Ok(None)
    );
}

fn login_code(owner: &Person, byte: u8) -> LoginCode {
    LoginCode::new(
        Digest::from_bytes([byte; 32]),
        owner.clone(),
        4000,
        Timestamp::from_secs(100),
    )
}

fn new_token(owner: &Person, byte: u8, at: u64) -> NewToken {
    NewToken::new(
        TokenId::from_random([byte; 16]),
        Digest::from_bytes([byte; 32]),
        owner.clone(),
        TokenLabel::try_from("laptop").unwrap(),
        Timestamp::from_secs(at),
    )
}

fn new_link(response: u8, flare: u8) -> NewLink {
    NewLink::new(
        ShareId::from_random([response; 16]),
        ShareId::from_random([flare; 16]),
        ShareVersion::try_from(1).unwrap(),
        Timestamp::from_secs(7),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn token_and_link_writes_whose_answers_are_lost_answer_success() {
    let (_, healthy, faulty) = pair(Fault::LoseEveryAnswer).await;
    let (_, owner) = person("owner@x.com");
    let code = login_code(&owner, 1);
    assert_eq!(faulty.tokens.issue_code(code.clone(), None).await, Ok(()));
    let (used, spent) = faulty
        .tokens
        .use_code(code.digest(), Timestamp::from_secs(110))
        .await
        .unwrap();
    assert_eq!(used, UsedCode::new(owner.clone(), 4000));

    // The settled use answers its own mark, which buys the first token.
    let first = new_token(&owner, 2, 10);
    assert_eq!(faulty.tokens.create(first.clone(), &spent).await, Ok(None));
    let second = new_token(&owner, 3, 20);
    let again = spent_code(&healthy.tokens, &owner, Digest::from_bytes([0xB3; 32]), 20)
        .await
        .unwrap();
    assert_eq!(
        faulty.tokens.create(second.clone(), &again).await,
        Ok(Some(first.id().clone()))
    );
    assert_eq!(
        faulty
            .tokens
            .revoke(second.id(), &owner, Timestamp::from_secs(30))
            .await,
        Ok(())
    );
    let revoked = healthy.tokens.get(second.id()).await.unwrap();
    assert_eq!(revoked.revoked(), Some(Timestamp::from_secs(30)));

    let ends = [ShareId::from_random([4; 16]), ShareId::from_random([5; 16])];
    created::create(&healthy, &[&ends[0], &ends[1]]).await;
    let linked = faulty.responses.link(new_link(4, 5)).await.unwrap();
    assert_eq!(linked.position, Position::new(1));
    assert_eq!(healthy.responses.head().await, Ok(Position::new(1)));
}

#[tokio::test(flavor = "multi_thread")]
async fn token_and_link_writes_that_never_arrive_answer_unavailable_and_write_nothing() {
    let (_, healthy, faulty) = pair(Fault::DropEveryRequest).await;
    let (_, owner) = person("owner@x.com");
    let code = login_code(&owner, 1);
    assert_eq!(
        faulty.tokens.issue_code(code.clone(), None).await,
        Err(TokenStoreError::Unavailable)
    );
    assert_eq!(
        healthy
            .tokens
            .use_code(code.digest(), Timestamp::from_secs(110))
            .await,
        Err(TokenStoreError::CodeRefused)
    );
    let token = new_token(&owner, 2, 10);
    let spent = spent_code(&healthy.tokens, &owner, Digest::from_bytes([0xB2; 32]), 10)
        .await
        .unwrap();
    assert_eq!(
        faulty.tokens.create(token.clone(), &spent).await,
        Err(TokenStoreError::Unavailable)
    );
    assert_eq!(
        healthy.tokens.get(token.id()).await,
        Err(TokenStoreError::NotFound)
    );
    assert_eq!(
        faulty.responses.link(new_link(4, 5)).await,
        Err(ResponseStoreError::Unavailable)
    );
    assert_eq!(healthy.responses.head().await, Ok(Position::new(0)));
}
