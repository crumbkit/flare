//! A share seeded with an item of every kind on the stand-ins, and reads
//! of the raw table and bucket that find every item and file naming a
//! share, whatever store wrote it.

use aws_sdk_dynamodb::types::AttributeValue;
use flare_aws::{DynamoGrantStore, DynamoShareStore};
use flare_aws::{HostedConfig, Stores};
use flare_core::{
    AccessRequest, AccessRequests, Admission, CommentBody, CommentId, CommentKey, CommentStore,
    DocumentText, Email, FileBytes, FileId, FileStore, Group, MediaType, NewComment, NewEntry,
    NewFile, NewLink, Person, PersonId, Position, Principal, Reader, ResponseStore, Role, SeenMark,
    SeenStore, ShareContent, ShareError, ShareId, ShareTitle, ShareVersion, Shares, Timestamp,
};
use std::collections::BTreeMap;

/// The ids of one seeded share.
#[derive(Debug, Clone)]
pub struct Seeded {
    /// The share.
    pub share: ShareId,
    /// Its owner.
    pub owner: PersonId,
    /// The reader who holds a grant, comments and has a seen marker.
    pub reader: PersonId,
    /// Its files.
    pub files: Vec<FileId>,
}

impl Seeded {
    /// The share whose id is `id`, with `files` files.
    #[must_use]
    pub fn new(id: [u8; 16], files: u8) -> Self {
        let share = ShareId::from_random(id);
        let tag = id[15];
        Self {
            owner: PersonId::try_from(format!("owner{tag}@example.com").as_str()).unwrap(),
            reader: PersonId::try_from(format!("reader{tag}@example.com").as_str()).unwrap(),
            files: (0..files)
                .map(|number| {
                    let mut file = id;
                    file[0] = number;
                    FileId::from_random(file)
                })
                .collect(),
            share,
        }
    }
}

fn at(seconds: u64) -> Timestamp {
    Timestamp::from_secs(seconds)
}

fn document() -> ShareContent {
    ShareContent::Document(DocumentText::try_from("# Notes\n").unwrap())
}

/// The principal of the person `id` names, an address.
#[must_use]
pub fn principal(id: &PersonId) -> Principal {
    let email = Email::try_from(id.as_str()).unwrap();
    Principal::with_email(email.principal_id(), email)
}

/// The share service over `stores`, which may grant to everyone.
#[must_use]
pub fn service(stores: &Stores) -> Shares<DynamoShareStore, DynamoGrantStore> {
    Shares::new(stores.shares.clone(), stores.grants.clone()).admitting(Admission::Listed, false)
}

/// Creates `id` for `owner`, unless it exists.
pub async fn create(stores: &Stores, id: &ShareId, owner: &PersonId) {
    let title = ShareTitle::try_from("Notes").unwrap();
    let created = service(stores)
        .create(&principal(owner), id.clone(), title, document(), at(10))
        .await;
    match created {
        Ok(_) | Err(ShareError::IdTaken) => {}
        Err(error) => panic!("{error:?}"),
    }
}

/// Writes `seeded` with an item of every kind under it: two versions, its
/// files, grants to its reader and to everyone, a comment and a reply, an
/// access request, the reader's seen marker, and a link each way with
/// `target`, each listed to the reader.
pub async fn seed(stores: &Stores, seeded: &Seeded, target: &ShareId) {
    let share = &seeded.share;
    create(stores, share, &seeded.owner).await;
    let target_owner = PersonId::try_from("target@example.com").unwrap();
    create(stores, target, &target_owner).await;
    let owner = principal(&seeded.owner);
    let service = service(stores);
    service
        .publish(&owner, share, document(), at(20))
        .await
        .unwrap();
    for file in &seeded.files {
        let new = NewFile::new(
            share.clone(),
            file.clone(),
            MediaType::try_from("image/png").unwrap(),
            FileBytes::try_from(b"image bytes".to_vec()).unwrap(),
        );
        stores.files.put(new).await.unwrap();
    }
    let reader = Person::try_from(seeded.reader.as_str()).unwrap();
    service
        .grant(&owner, share, &reader, Role::Reader, at(30))
        .await
        .unwrap();
    service
        .grant_group(&owner, share, &Group::Everyone, at(30))
        .await
        .unwrap();
    let mut comment = [0x40; 16];
    comment[15] = share.as_str().as_bytes()[31];
    let first = CommentId::from_random(comment);
    comment[0] = 0x41;
    let reply = CommentId::from_random(comment);
    for (id, parent, key) in [(&first, None, "first"), (&reply, Some(&first), "second")] {
        let new = NewComment::new(
            id.clone(),
            share.clone(),
            parent.cloned(),
            seeded.reader.clone(),
            CommentBody::try_from("A comment").unwrap(),
            CommentKey::try_from(key).unwrap(),
            at(40),
        );
        stores.comments.add(new).await.unwrap();
    }
    stores
        .comments
        .edit(&first, CommentBody::try_from("Edited").unwrap(), at(41))
        .await
        .unwrap();
    let requester = PersonId::try_from("asker@example.com").unwrap();
    let ask = AccessRequest::new(share.clone(), seeded.owner.clone(), requester, at(1_000));
    stores.access.ask(ask).await.unwrap();
    let mark = SeenMark::new(Position::new(1), ShareVersion::first(), at(50));
    stores.seen.mark(&seeded.reader, share, mark).await.unwrap();
    for (response, flare) in [(share, target), (target, share)] {
        let new = NewLink::new(
            response.clone(),
            flare.clone(),
            ShareVersion::first(),
            at(60),
        );
        let link = stores.responses.link(new).await.unwrap();
        let entry = NewEntry::new(Reader::Person(seeded.reader.clone()), link);
        stores.responses.index(vec![entry]).await.unwrap();
    }
}

/// Every item of the table, each as its attributes in name order.
async fn all_items(config: &HostedConfig) -> Vec<BTreeMap<String, AttributeValue>> {
    let client = crate::stand_in::dynamodb_client();
    let mut items = Vec::new();
    let mut start = None;
    loop {
        let page = client
            .scan()
            .table_name(config.table().as_str())
            .consistent_read(true)
            .set_exclusive_start_key(start)
            .send()
            .await
            .unwrap();
        for item in page.items() {
            items.push(item.clone().into_iter().collect());
        }
        match page.last_evaluated_key {
            Some(next) if !next.is_empty() => start = Some(next),
            _ => return items,
        }
    }
}

/// Whether any text in `value`, nested or not, holds `id`.
fn holds(value: &AttributeValue, id: &str) -> bool {
    match value {
        AttributeValue::S(text) => text.contains(id),
        AttributeValue::L(list) => list.iter().any(|value| holds(value, id)),
        AttributeValue::M(map) => map.values().any(|value| holds(value, id)),
        _ => false,
    }
}

/// The partition and sort key of every item in the table, as `pk sk`.
pub async fn all_keys(config: &HostedConfig) -> Vec<String> {
    let text = |item: &BTreeMap<String, AttributeValue>, name: &str| {
        item.get(name)
            .and_then(|value| value.as_s().ok())
            .cloned()
            .unwrap_or_default()
    };
    all_items(config)
        .await
        .iter()
        .map(|item| format!("{} {}", text(item, "pk"), text(item, "sk")))
        .collect()
}

/// Every item that holds `share`'s id in its key or in any attribute,
/// written out whole and sorted, so two reads compare.
pub async fn items_naming(config: &HostedConfig, share: &ShareId) -> Vec<String> {
    let mut found: Vec<String> = all_items(config)
        .await
        .into_iter()
        .filter(|item| item.values().any(|value| holds(value, share.as_str())))
        .map(|item| format!("{item:?}"))
        .collect();
    found.sort();
    found
}

/// The key of every item that holds `share`'s id in its key or in any
/// attribute, as `pk sk`, sorted.
pub async fn keys_naming(config: &HostedConfig, share: &ShareId) -> Vec<String> {
    let text = |item: &BTreeMap<String, AttributeValue>, name: &str| {
        item.get(name)
            .and_then(|value| value.as_s().ok())
            .cloned()
            .unwrap_or_default()
    };
    let mut found: Vec<String> = all_items(config)
        .await
        .into_iter()
        .filter(|item| item.values().any(|value| holds(value, share.as_str())))
        .map(|item| format!("{} {}", text(&item, "pk"), text(&item, "sk")))
        .collect();
    found.sort();
    found
}

/// Every object key in the bucket that holds `share`'s id, sorted.
pub async fn files_naming(config: &HostedConfig, share: &ShareId) -> Vec<String> {
    let client = crate::stand_in::s3_client();
    let mut found = Vec::new();
    let mut token = None;
    loop {
        let page = client
            .list_objects_v2()
            .bucket(config.bucket().as_str())
            .set_continuation_token(token)
            .send()
            .await
            .unwrap();
        found.extend(
            page.contents()
                .iter()
                .filter_map(|object| object.key())
                .filter(|key| key.contains(share.as_str()))
                .map(str::to_owned),
        );
        match page.next_continuation_token {
            Some(next) => token = Some(next),
            None => break,
        }
    }
    found.sort();
    found
}
