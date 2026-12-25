//! The table's items: shares, versions, grants and list entries, to and
//! from DynamoDB's attribute maps.
//!
//! A read item that lacks an attribute, or holds one that its type refuses,
//! is [`Malformed`], and the store answers unavailable for it.

use crate::dynamodb::keys::{Key, entry_of, grantee_of};
use aws_sdk_dynamodb::types::AttributeValue;
use flare_core::{
    DocumentText, FileId, Grant, HtmlFile, MailDomain, PersonId, PrincipalId, Role, Share,
    ShareContent, ShareId, ShareKind, ShareTitle, ShareVersion, SharedVersion, Timestamp,
};
use std::collections::HashMap;

mod audience;
mod images;
mod names;

use audience::{read_recorded, with_recorded};
use images::{read_images, with_images};
pub(crate) use names::{ItemKind, attr};

/// One item as DynamoDB holds it.
pub(crate) type Item = HashMap<String, AttributeValue>;

/// An item of this kind lacks an attribute or holds a refused value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Malformed(pub(crate) ItemKind);

/// The value of a `rev`, such as a grant's or a session guard's, or of a
/// login code's `used_by`: 128 random bits as 32 lower-case hexadecimal
/// characters, new on every write of the item, so a write conditioned on
/// it applies only to the item the writer read, and a settling read can
/// tell its own write from another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Rev(String);

impl Rev {
    /// A new random `rev`, or `None` when the system has no randomness.
    pub(crate) fn fresh() -> Option<Self> {
        crate::dynamodb::random_hex().map(Self)
    }

    /// The `rev` that 16 bytes give.
    #[cfg(test)]
    pub(crate) fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(crate::dynamodb::hex(&bytes))
    }

    /// The `rev` that `text` spells, or `None` when it is not 32 lower-case
    /// hexadecimal characters.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let spelled = text.len() == 32
            && text
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
        spelled.then(|| Self(text.to_owned()))
    }

    /// The `rev` that an item holds.
    pub(crate) fn from_text(text: &str) -> Self {
        Self(text.to_owned())
    }

    /// The `rev` as text.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// A grant as the table holds it, with its `rev`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Held {
    pub(crate) grant: Grant,
    pub(crate) rev: Rev,
}

pub(crate) fn text(value: &str) -> AttributeValue {
    AttributeValue::S(value.to_owned())
}

pub(crate) fn number(value: u64) -> AttributeValue {
    AttributeValue::N(value.to_string())
}

pub(crate) fn keyed(
    key: &Key,
    attributes: impl IntoIterator<Item = (&'static str, AttributeValue)>,
) -> Item {
    let mut item = Item::from([
        (attr::PK.to_owned(), text(&key.pk)),
        (attr::SK.to_owned(), text(&key.sk)),
    ]);
    item.extend(
        attributes
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value)),
    );
    item
}

/// The name of a kind of share, or `None` for a kind this crate does not
/// store yet.
fn kind_name(kind: ShareKind) -> Option<&'static str> {
    match kind {
        ShareKind::Document => Some("document"),
        ShareKind::Html => Some("html"),
        _ => None,
    }
}

pub(crate) fn role_name(role: Role) -> &'static str {
    match role {
        Role::Reader => "reader",
        Role::Admin => "admin",
    }
}

/// Reads the text attribute `name`.
pub(crate) fn read_text<'a>(
    item: &'a Item,
    name: &str,
    kind: ItemKind,
) -> Result<&'a str, Malformed> {
    match item.get(name) {
        Some(AttributeValue::S(value)) => Ok(value),
        _ => Err(Malformed(kind)),
    }
}

/// Reads the `admit_domain` attribute: `None` when the item has none,
/// which every item made under no `domain` rule and every item from before
/// the attribute is. A value that is not a text domain is malformed.
pub(crate) fn read_admit_domain(
    item: &Item,
    kind: ItemKind,
) -> Result<Option<MailDomain>, Malformed> {
    match item.get(attr::ADMIT_DOMAIN) {
        None => Ok(None),
        Some(AttributeValue::S(value)) => MailDomain::try_from(value.as_str())
            .map(Some)
            .map_err(|_| Malformed(kind)),
        Some(_) => Err(Malformed(kind)),
    }
}

/// The `admit_domain` attribute of an item made under the `domain` rule of
/// `domain`, or nothing when no `domain` rule admitted it.
pub(crate) fn admit_domain(domain: Option<&MailDomain>) -> Option<(String, AttributeValue)> {
    domain.map(|domain| (attr::ADMIT_DOMAIN.to_owned(), text(domain.as_str())))
}

/// Reads the number attribute `name`.
pub(crate) fn read_number(item: &Item, name: &str, kind: ItemKind) -> Result<u64, Malformed> {
    match item.get(name) {
        Some(AttributeValue::N(value)) => value.parse().map_err(|_| Malformed(kind)),
        _ => Err(Malformed(kind)),
    }
}

/// A person's id: any principal id that is not a group's.
fn read_person(item: &Item, name: &str, kind: ItemKind) -> Result<PersonId, Malformed> {
    PersonId::try_from(read_text(item, name, kind)?).map_err(|_| Malformed(kind))
}

fn read_time(item: &Item, kind: ItemKind) -> Result<Timestamp, Malformed> {
    read_number(item, attr::CREATED, kind).map(Timestamp::from_secs)
}

fn read_kind(item: &Item, kind: ItemKind) -> Result<ShareKind, Malformed> {
    match read_text(item, attr::KIND, kind)? {
        "document" => Ok(ShareKind::Document),
        "html" => Ok(ShareKind::Html),
        _ => Err(Malformed(kind)),
    }
}

fn read_title(item: &Item, kind: ItemKind) -> Result<ShareTitle, Malformed> {
    ShareTitle::try_from(read_text(item, attr::TITLE, kind)?).map_err(|_| Malformed(kind))
}

fn read_latest(item: &Item, kind: ItemKind) -> Result<ShareVersion, Malformed> {
    let latest = u32::try_from(read_number(item, attr::LATEST, kind)?);
    latest
        .ok()
        .and_then(|latest| ShareVersion::try_from(latest).ok())
        .ok_or(Malformed(kind))
}

/// The role in an item, or `None` when it has none it can read.
pub(crate) fn role_of(item: &Item) -> Option<Role> {
    match item.get(attr::ROLE) {
        Some(AttributeValue::S(role)) if role == "reader" => Some(Role::Reader),
        Some(AttributeValue::S(role)) if role == "admin" => Some(Role::Admin),
        _ => None,
    }
}

fn read_role(item: &Item, kind: ItemKind) -> Result<Role, Malformed> {
    role_of(item).ok_or(Malformed(kind))
}

/// A share's item, or `None` for a kind of share this crate does not store.
pub(crate) fn share_item(share: &Share) -> Option<Item> {
    Some(keyed(
        &Key::share(share.id()),
        [
            (attr::OWNER, text(share.owner().as_str())),
            (attr::KIND, text(kind_name(share.kind())?)),
            (attr::TITLE, text(share.title().as_str())),
            (attr::CREATED, number(share.created().as_secs())),
            (attr::LATEST, number(u64::from(share.latest().get()))),
        ],
    ))
}

/// The share that the item of share `id` holds.
pub(crate) fn share_from(item: &Item, id: &ShareId) -> Result<Share, Malformed> {
    let kind = ItemKind::Share;
    Ok(Share::new(
        id.clone(),
        read_person(item, attr::OWNER, kind)?,
        read_kind(item, kind)?,
        read_title(item, kind)?,
        read_time(item, kind)?,
        read_latest(item, kind)?,
    ))
}

/// A version's item, or `None` for a kind of content this crate does not
/// store.
pub(crate) fn version_item(version: &SharedVersion) -> Option<Item> {
    let (kind, body): (ShareKind, Vec<(&'static str, AttributeValue)>) = match version.content() {
        ShareContent::Document(document) => (
            ShareKind::Document,
            vec![(attr::TEXT, text(document.as_str()))],
        ),
        ShareContent::Html(html) => (
            ShareKind::Html,
            vec![
                (attr::HTML_FILE, text(html.file().as_str())),
                (attr::HTML_SIZE, number(u64::try_from(html.size()).ok()?)),
            ],
        ),
        _ => return None,
    };
    let item = keyed(
        &Key::version(version.share(), version.number()),
        [
            (attr::KIND, text(kind_name(kind)?)),
            (attr::PUBLISHED_BY, text(version.published_by().as_str())),
            (attr::CREATED, number(version.created().as_secs())),
        ]
        .into_iter()
        .chain(body),
    );
    Some(with_images(item, version.images()))
}

/// The version `number` of share `id` that its item holds.
pub(crate) fn version_from(
    item: &Item,
    id: &ShareId,
    number: ShareVersion,
) -> Result<SharedVersion, Malformed> {
    let kind = ItemKind::Version;
    let content = match read_kind(item, kind)? {
        ShareKind::Document => DocumentText::try_from(read_text(item, attr::TEXT, kind)?)
            .map(ShareContent::Document)
            .map_err(|_| Malformed(kind))?,
        ShareKind::Html => {
            let file = FileId::try_from(read_text(item, attr::HTML_FILE, kind)?)
                .map_err(|_| Malformed(kind))?;
            let size = usize::try_from(read_number(item, attr::HTML_SIZE, kind)?)
                .map_err(|_| Malformed(kind))?;
            HtmlFile::new(file, size)
                .map(ShareContent::Html)
                .map_err(|_| Malformed(kind))?
        }
        _ => return Err(Malformed(kind)),
    };
    Ok(SharedVersion::new(
        id.clone(),
        number,
        content,
        read_person(item, attr::PUBLISHED_BY, kind)?,
        read_time(item, kind)?,
    )
    .with_images(read_images(item)?))
}

/// A share's entry in its owner's list, or `None` for a kind of share this
/// crate does not store.
pub(crate) fn owner_entry_item(share: &Share) -> Option<Item> {
    Some(keyed(
        &Key::owner_entry(share.owner(), share.created(), share.id()),
        [
            (attr::KIND, text(kind_name(share.kind())?)),
            (attr::TITLE, text(share.title().as_str())),
            (attr::CREATED, number(share.created().as_secs())),
            (attr::LATEST, number(u64::from(share.latest().get()))),
        ],
    ))
}

/// The share that an entry in `owner`'s list holds.
pub(crate) fn owner_entry_from(item: &Item, owner: &PersonId) -> Result<Share, Malformed> {
    let kind = ItemKind::OwnerEntry;
    let (created, id) = entry_of(read_text(item, attr::SK, kind)?).ok_or(Malformed(kind))?;
    Ok(Share::new(
        id,
        owner.clone(),
        read_kind(item, kind)?,
        read_title(item, kind)?,
        created,
        read_latest(item, kind)?,
    ))
}

/// A grant's item, with its `rev`.
pub(crate) fn grant_item(grant: &Grant, rev: &Rev) -> Item {
    let item = keyed(
        &Key::grant(grant.share(), grant.grantee()),
        [
            (attr::ROLE, text(role_name(grant.role()))),
            (attr::GRANTED_BY, text(grant.granted_by().as_str())),
            (attr::CREATED, number(grant.created().as_secs())),
            (attr::REV, text(rev.as_str())),
        ],
    );
    with_recorded(item, grant)
}

/// The grant on share `id` that a grant item holds, with its `rev`.
pub(crate) fn grant_from(item: &Item, id: &ShareId) -> Result<Held, Malformed> {
    let kind = ItemKind::Grant;
    let grantee = grantee_of(read_text(item, attr::SK, kind)?).ok_or(Malformed(kind))?;
    let grant = Grant::new(
        id.clone(),
        grantee,
        read_role(item, kind)?,
        read_person(item, attr::GRANTED_BY, kind)?,
        read_time(item, kind)?,
    );
    let grant = read_recorded(grant, item, kind)?;
    let rev = Rev(read_text(item, attr::REV, kind)?.to_owned());
    Ok(Held { grant, rev })
}

/// A grant's entry in its grantee's list.
pub(crate) fn grantee_entry_item(grant: &Grant) -> Item {
    let item = keyed(
        &Key::grantee_entry(grant.grantee(), grant.created(), grant.share()),
        [
            (attr::ROLE, text(role_name(grant.role()))),
            (attr::GRANTED_BY, text(grant.granted_by().as_str())),
            (attr::CREATED, number(grant.created().as_secs())),
        ],
    );
    with_recorded(item, grant)
}

/// The grant that an entry in `grantee`'s list holds.
pub(crate) fn grantee_entry_from(item: &Item, grantee: &PrincipalId) -> Result<Grant, Malformed> {
    let kind = ItemKind::GranteeEntry;
    let (created, id) = entry_of(read_text(item, attr::SK, kind)?).ok_or(Malformed(kind))?;
    let grant = Grant::new(
        id,
        grantee.clone(),
        read_role(item, kind)?,
        read_person(item, attr::GRANTED_BY, kind)?,
        created,
    );
    read_recorded(grant, item, kind)
}

/// The `rev` in a grant item, or `None` when it has none.
pub(crate) fn rev_of(item: &Item) -> Option<&str> {
    match item.get(attr::REV) {
        Some(AttributeValue::S(rev)) => Some(rev),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
