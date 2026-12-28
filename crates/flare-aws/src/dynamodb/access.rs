//! [`DynamoAccessRequests`], flare-core's `AccessRequests` on the table.
//!
//! A request is two items that one transaction writes: the flare's item,
//! `ASK#<flare>` / `R#<requester>`, and the owner's item,
//! `ASKOF#<owner>` / `A#<20-digit inverted time>#<flare>#<requester>`,
//! which lists the owner's requests newest first. The owner's list and a
//! flare's list both read the owner's items. Both items carry the
//! request's expiry in `expires_at`, so the table's time-to-live removes
//! them some time after it. The flare's item is put only while it is
//! absent or expired, so one person holds one live request per flare. A
//! replaced expired request leaves its old owner item until the
//! time-to-live removes it, and every read skips an expired item.
//!
//! The same transaction raises the requester's count of the UTC day,
//! `ASKBY#<requester>` / `D#<yyyymmdd>`, only below the day's limit. The
//! count item's `expires_at` is two days after the day starts, so the
//! table's time-to-live removes it once no ask can read it. A repeat of a
//! live request returns before the transaction is built, so it never
//! raises the count.

use crate::dynamodb::Table;
use crate::dynamodb::cancel::Classified;
use crate::dynamodb::items::{
    Item, ItemKind, Malformed, attr, keyed, number, read_number, read_text, text,
};
use crate::dynamodb::keys::Key;
use crate::dynamodb::live;
use crate::dynamodb::retry::{Attempt, Sent, Settled, Token, run};
use crate::dynamodb::settle::malformed;
use crate::dynamodb::transact::{ABSENT, ItemRole, Transaction, key_map, names, put, values};
use aws_sdk_dynamodb::types::{Put, TransactWriteItem, Update};
use flare_core::{
    AccessRequest, AccessRequests, AccessRequestsError, Asked, MAX_LISTED_REQUESTS,
    MAX_NEW_REQUESTS_PER_DAY, PersonId, RequestList, ShareId, Timestamp,
};

/// Keeps access requests in the table.
#[derive(Debug, Clone)]
pub struct DynamoAccessRequests {
    table: Table,
    day_limit: usize,
}

impl DynamoAccessRequests {
    pub(crate) fn from_table(table: Table) -> Self {
        Self {
            table,
            day_limit: MAX_NEW_REQUESTS_PER_DAY,
        }
    }

    /// The same store with `limit` new requests per person and day, so a
    /// test reaches the limit with a few requests.
    #[cfg(any(test, feature = "testing"))]
    #[must_use]
    pub fn with_day_limit(mut self, limit: usize) -> Self {
        self.day_limit = limit;
        self
    }
}

/// How long a day's count item lives after its day starts: two days, in
/// seconds, so it outlives every ask of its day.
const DAY_COUNT_LIFE: u64 = 2 * 24 * 60 * 60;

/// Raises the requester's count of the request's day by one only below
/// `limit`, and sets the item's expiry.
fn day_count(table: &str, request: &AccessRequest, limit: usize) -> Option<TransactWriteItem> {
    let key = Key::asks_by(&request.requester, request.day());
    let expires = request.day_start().as_secs().saturating_add(DAY_COUNT_LIFE);
    let update = Update::builder()
        .table_name(table)
        .set_key(Some(key_map(&key)))
        .update_expression("ADD #n :one SET #t = :expires")
        .condition_expression("attribute_not_exists(#n) OR #n < :max")
        .set_expression_attribute_names(Some(names(&[("#n", attr::COUNT), ("#t", attr::TTL)])))
        .set_expression_attribute_values(Some(values(vec![
            (":one", number(1)),
            (":expires", number(expires)),
            (":max", number(u64::try_from(limit).ok()?)),
        ])))
        .build()
        .ok()?;
    Some(TransactWriteItem::builder().update(update).build())
}

/// The partition of a flare's requests.
pub(crate) fn flare_partition(flare: &ShareId) -> String {
    format!("ASK#{}", flare.as_str())
}

/// The partition of an owner's requests.
fn owner_partition(owner: &PersonId) -> String {
    format!("ASKOF#{}", owner.as_str())
}

/// The most of the owner's items one query of a flare's list reads. An
/// item is about 250 bytes, so 1,000 are about 250 KB, under DynamoDB's
/// 1 MB page, and one query is one page.
const OWNER_ITEMS_PER_QUERY: usize = 1_000;

/// The sort key prefix of a request under its flare.
const FLARE_PREFIX: &str = "R#";

/// The sort key prefix of a request under its owner.
const OWNER_PREFIX: &str = "A#";

fn flare_key(flare: &ShareId, requester: &PersonId) -> Key {
    Key {
        pk: flare_partition(flare),
        sk: format!("{FLARE_PREFIX}{}", requester.as_str()),
    }
}

/// `A#<inverted time>#<flare>#<requester>`. The time is `u64::MAX - asked`
/// in 20 digits, so an ascending query lists the newest first.
pub(crate) fn owner_key(request: &AccessRequest) -> Key {
    let inverted = u64::MAX - request.asked.as_secs();
    Key {
        pk: owner_partition(&request.owner),
        sk: format!(
            "{OWNER_PREFIX}{inverted:020}#{}#{}",
            request.flare.as_str(),
            request.requester.as_str()
        ),
    }
}

fn item(key: &Key, request: &AccessRequest) -> Item {
    keyed(
        key,
        [
            (attr::FLARE, text(request.flare.as_str())),
            (attr::OWNER, text(request.owner.as_str())),
            (attr::PRINCIPAL, text(request.requester.as_str())),
            (attr::CREATED, number(request.asked.as_secs())),
            (attr::TTL, number(request.expires().as_secs())),
        ],
    )
}

pub(crate) fn request_of(item: &Item) -> Result<AccessRequest, Malformed> {
    let kind = ItemKind::AccessRequest;
    let flare =
        ShareId::try_from(read_text(item, attr::FLARE, kind)?).map_err(|_| Malformed(kind))?;
    let owner =
        PersonId::try_from(read_text(item, attr::OWNER, kind)?).map_err(|_| Malformed(kind))?;
    let requester =
        PersonId::try_from(read_text(item, attr::PRINCIPAL, kind)?).map_err(|_| Malformed(kind))?;
    let asked = Timestamp::from_secs(read_number(item, attr::CREATED, kind)?);
    Ok(AccessRequest::new(flare, owner, requester, asked))
}

/// The request of `requester` on `flare`, live or not.
async fn read_held(
    table: &Table,
    flare: &ShareId,
    requester: &PersonId,
) -> Result<Option<AccessRequest>, AccessRequestsError> {
    let item = table
        .get(&flare_key(flare, requester), ItemKind::AccessRequest)
        .await
        .map_err(|_| AccessRequestsError::Unavailable)?;
    item.as_ref().map(request_of).transpose().map_err(|error| {
        malformed(error);
        AccessRequestsError::Unavailable
    })
}

/// Puts the flare's item only while it is absent or expired at `now`.
fn put_unless_live(table: &str, item: Item, now: Timestamp) -> Option<TransactWriteItem> {
    let put = Put::builder()
        .table_name(table)
        .set_item(Some(item))
        .condition_expression("attribute_not_exists(pk) OR #t <= :now")
        .set_expression_attribute_names(Some(names(&[("#t", attr::TTL)])))
        .set_expression_attribute_values(Some(values(vec![(":now", number(now.as_secs()))])))
        .build()
        .ok()?;
    Some(TransactWriteItem::builder().put(put).build())
}

struct AskOp<'a> {
    table: &'a Table,
    request: &'a AccessRequest,
    day_limit: usize,
}

impl Attempt for AskOp<'_> {
    type Built = Transaction;
    type Done = Asked;
    type Refused = AccessRequestsError;

    async fn build(&self) -> Result<Transaction, Sent<Asked, AccessRequestsError>> {
        let request = self.request;
        let held = read_held(self.table, &request.flare, &request.requester)
            .await
            .map_err(|_| Sent::Unavailable)?;
        if let Some(held) = held.filter(|held| held.lives_at(request.asked)) {
            return Err(Sent::Done(Asked::AlreadySent(held)));
        }
        let name = self.table.name();
        let mut transaction = Transaction::default();
        let at_flare = flare_key(&request.flare, &request.requester);
        transaction.push(
            ItemRole::AccessRequestItem,
            put_unless_live(name, item(&at_flare, request), request.asked)
                .ok_or(Sent::Unavailable)?,
        );
        let at_owner = owner_key(request);
        transaction.push(
            ItemRole::AccessRequestEntry,
            put(name, item(&at_owner, request), Some(ABSENT)).ok_or(Sent::Unavailable)?,
        );
        transaction.push(
            ItemRole::AccessRequestDay,
            day_count(name, request, self.day_limit).ok_or(Sent::Unavailable)?,
        );
        live::guarded(name, &[&request.flare], transaction).ok_or(Sent::Unavailable)
    }

    async fn send(&self, built: &Transaction, token: &Token) -> Sent<Asked, AccessRequestsError> {
        match self.table.transact(built, token, "access request").await {
            Ok(()) => Sent::Done(Asked::Sent(self.request.clone())),
            Err(classified) => ask_failed(classified),
        }
    }

    /// The flare's item holding this request means the write landed.
    async fn settle(&self, _built: &Transaction) -> Settled<Asked> {
        let request = self.request;
        match read_held(self.table, &request.flare, &request.requester).await {
            Ok(Some(held)) if &held == request => Settled::Matches(Asked::Sent(held)),
            Ok(_) => Settled::Differs,
            Err(_) => Settled::Unavailable,
        }
    }
}

/// What a failed ask means. The day's count at its limit means the limit
/// is reached. Otherwise another ask stored a live request since the read,
/// so a fresh read answers it. The flare's item ranks before the count, so
/// a repeat that met the other ask reads again and answers the first
/// request.
pub(super) fn ask_failed(classified: Classified) -> Sent<Asked, AccessRequestsError> {
    classified.sent(|role, _| match role {
        ItemRole::AccessRequestDay => Sent::Done(Asked::LimitReached),
        ItemRole::LiveShare => Sent::Refused(AccessRequestsError::ShareMissingOrDeleting),
        _ => Sent::Again,
    })
}

impl DynamoAccessRequests {
    /// The live requests at `now` among the owner's items, newest first,
    /// that `keep` admits: at most [`MAX_LISTED_REQUESTS`], and whether
    /// more exist.
    ///
    /// The owner's items sort newest first, and every request lives for
    /// the same time, so the live ones come before every expired one. The
    /// read stops at the first expired item or once one more than the list
    /// holds is kept, which says that more exist. A flare's list keeps
    /// only the flare's items, so it reads the owner's newer requests on
    /// other flares too: at worst every live request of the owner, which
    /// for 10,000 is 10 queries and about 610 read units. A sort key by
    /// time under the flare would read only the flare's items, once owners
    /// draw that many.
    async fn owned(
        &self,
        owner: &PersonId,
        now: Timestamp,
        keep: impl Fn(&AccessRequest) -> bool,
    ) -> Result<RequestList, AccessRequestsError> {
        let kind = ItemKind::AccessRequest;
        let unavailable = |error: Malformed| {
            malformed(error);
            AccessRequestsError::Unavailable
        };
        let partition = owner_partition(owner);
        let mut live = Vec::new();
        let mut start: Option<Key> = None;
        loop {
            let items = self
                .table
                .query(
                    &partition,
                    OWNER_PREFIX,
                    OWNER_ITEMS_PER_QUERY,
                    start.as_ref(),
                    kind,
                )
                .await
                .map_err(|_| AccessRequestsError::Unavailable)?;
            for item in &items {
                let request = request_of(item).map_err(unavailable)?;
                if !request.lives_at(now) {
                    return Ok(RequestList::newest(live));
                }
                if keep(&request) {
                    live.push(request);
                    if live.len() > MAX_LISTED_REQUESTS {
                        return Ok(RequestList::newest(live));
                    }
                }
            }
            match items.last() {
                Some(last) if items.len() == OWNER_ITEMS_PER_QUERY => {
                    let sk = read_text(last, attr::SK, kind).map_err(unavailable)?;
                    start = Some(Key {
                        pk: partition.clone(),
                        sk: sk.to_owned(),
                    });
                }
                _ => return Ok(RequestList::newest(live)),
            }
        }
    }
}

impl AccessRequests for DynamoAccessRequests {
    async fn ask(&self, request: AccessRequest) -> Result<Asked, AccessRequestsError> {
        let op = AskOp {
            table: &self.table,
            request: &request,
            day_limit: self.day_limit,
        };
        run(self.table.policy(), &op)
            .await
            .result(AccessRequestsError::Unavailable)
    }

    async fn get(
        &self,
        flare: &ShareId,
        requester: &PersonId,
        now: Timestamp,
    ) -> Result<Option<AccessRequest>, AccessRequestsError> {
        Ok(read_held(&self.table, flare, requester)
            .await?
            .filter(|held| held.lives_at(now)))
    }

    async fn on_flare(
        &self,
        flare: &ShareId,
        owner: &PersonId,
        now: Timestamp,
    ) -> Result<RequestList, AccessRequestsError> {
        self.owned(owner, now, |request| &request.flare == flare)
            .await
    }

    async fn of_owner(
        &self,
        owner: &PersonId,
        now: Timestamp,
    ) -> Result<RequestList, AccessRequestsError> {
        self.owned(owner, now, |_| true).await
    }
}

#[cfg(test)]
mod tests;
