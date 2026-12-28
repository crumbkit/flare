//! Unit tests of who sees an access request: the owner's reading view and
//! request list hold it, and an admin's hold nothing. The share API's HTTP
//! routes cannot grant the admin role, so the server tests cover the
//! reader and the requester and these cover the admin.

use super::super::{Api, Call, Sharing};
use super::AskRefusal;
use flare_auth_oidc::Admit;
use flare_core::memory::{
    MemoryAccessRequests, MemoryCommentStore, MemoryCursorStore, MemoryGrantStore,
    MemoryResponseStore, MemorySeenStore, MemoryShareDeletes, MemoryShareStore, MemoryTokenStore,
};
use flare_core::{
    AllAdmitted, ByIdentity, DocumentText, Email, Flares, IdentityKind, NewFlare, Person,
    Principal, Role, ShareContent, ShareId, ShareTitle, Timestamp,
};

const NOW: Timestamp = Timestamp::from_secs(1_800_000_000);
const ID: &str = "0123456789abcdef0123456789abcdef";

fn person(address: &str) -> Principal {
    let email = Email::try_from(address).unwrap();
    Principal::with_email(email.principal_id(), email)
}

/// The requesters each caller's `GET /api/access-requests` lists.
async fn listed(api: &impl Api, who: &Principal) -> Vec<String> {
    let (_, body) = api.run(who, Call::AccessRequests, NOW).await.unwrap();
    let list: serde_json::Value = serde_json::from_str(&body.unwrap()).unwrap();
    list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["requester"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn an_admin_sees_no_request_that_the_owner_sees() {
    let (ana, bob, carol) = (
        person("ana@example.org"),
        person("bob@example.org"),
        person("carol@example.org"),
    );
    let flares = Flares::new(
        MemoryShareStore::new(),
        MemoryGrantStore::new(),
        MemoryResponseStore::new(),
        MemoryCommentStore::new(),
        MemoryCursorStore::new(),
        AllAdmitted,
    );
    let id = ShareId::try_from(ID).unwrap();
    let new = NewFlare::new(
        id.clone(),
        ShareTitle::try_from("Plan").unwrap(),
        ShareContent::Document(DocumentText::try_from("# Plan\n").unwrap()),
        Vec::new(),
        Vec::new(),
    );
    flares.share(&ana, new, NOW).await.unwrap();
    let bob_person = Person::from(Email::try_from("bob@example.org").unwrap());
    flares
        .shares()
        .grant(&ana, &id, &bob_person, Role::Admin, NOW)
        .await
        .unwrap();
    let api = Sharing::new(
        flares,
        MemoryTokenStore::default(),
        ByIdentity(IdentityKind::Email),
        Admit::Anyone,
    )
    .with_access_requests(MemoryAccessRequests::new());
    api.ask(&carol, ID, NOW).await.unwrap();
    let by_owner = api.read(&ana, ID, None, NOW).await.unwrap();
    assert_eq!(by_owner.asked, vec!["carol@example.org".to_owned()]);
    assert_eq!(
        listed(&api, &ana).await,
        vec!["carol@example.org".to_owned()]
    );
    let by_admin = api.read(&bob, ID, None, NOW).await.unwrap();
    assert!(by_admin.asked.is_empty(), "{:?}", by_admin.asked);
    assert!(listed(&api, &bob).await.is_empty());
}

#[tokio::test]
async fn an_ask_that_the_store_refuses_for_a_missing_flare_answers_not_found() {
    let (ana, carol) = (person("ana@example.org"), person("carol@example.org"));
    let flares = Flares::new(
        MemoryShareStore::new(),
        MemoryGrantStore::new(),
        MemoryResponseStore::new(),
        MemoryCommentStore::new(),
        MemoryCursorStore::new(),
        AllAdmitted,
    );
    let new = NewFlare::new(
        ShareId::try_from(ID).unwrap(),
        ShareTitle::try_from("Plan").unwrap(),
        ShareContent::Document(DocumentText::try_from("# Plan\n").unwrap()),
        Vec::new(),
        Vec::new(),
    );
    flares.share(&ana, new, NOW).await.unwrap();
    // The request store reads a share store that holds no flare.
    let requests = MemoryAccessRequests::new();
    let _linked = MemoryShareDeletes::new(
        &MemoryShareStore::new(),
        &MemoryGrantStore::new(),
        &MemoryCommentStore::new(),
        &requests,
        &MemoryResponseStore::new(),
        &MemorySeenStore::new(),
    );
    let api = Sharing::new(
        flares,
        MemoryTokenStore::default(),
        ByIdentity(IdentityKind::Email),
        Admit::Anyone,
    )
    .with_access_requests(requests);
    assert_eq!(api.ask(&carol, ID, NOW).await, Err(AskRefusal::NotFound));
}
