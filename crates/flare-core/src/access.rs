//! Access requests: a signed-in person who holds a flare's link and has no
//! standing in it asks the flare's owner for access.
//!
//! A request names the flare, its owner, the person who asked and when.
//! It lives for [`ACCESS_REQUEST_LIFE`] after it was made and is gone from
//! then on, so the person can ask again. A request grants nothing: access
//! changes only through a grant. While a request lives, a second request of
//! the same person on the same flare writes nothing and answers the first.
//!
//! One person makes at most [`MAX_NEW_REQUESTS_PER_DAY`] new requests in
//! one UTC day, across every flare. A further ask that day writes nothing
//! and answers [`Asked::LimitReached`]. A repeat of a live request is not a
//! new request, so it does not count.

use crate::name::PrincipalId;
use crate::share::ShareId;
use crate::time::Timestamp;

/// How long a request lives after it was made: 30 days, in seconds.
pub const ACCESS_REQUEST_LIFE: u64 = 30 * 24 * 60 * 60;

/// The most requests one list answers. A list of more says that more
/// exist.
pub const MAX_LISTED_REQUESTS: usize = 100;

/// The most new requests one person makes in one UTC day, across every
/// flare.
pub const MAX_NEW_REQUESTS_PER_DAY: usize = 20;

/// The length of a day, in seconds.
const DAY: u64 = 24 * 60 * 60;

/// One person's request for access to one flare.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct AccessRequest {
    /// The flare asked for.
    pub flare: ShareId,
    /// The flare's owner, whose list holds the request.
    pub owner: PrincipalId,
    /// The person who asked.
    pub requester: PrincipalId,
    /// When the person asked.
    pub asked: Timestamp,
}

impl AccessRequest {
    /// A request of `requester` for `flare`, which `owner` owns, made at
    /// `asked`.
    #[must_use]
    pub fn new(
        flare: ShareId,
        owner: PrincipalId,
        requester: PrincipalId,
        asked: Timestamp,
    ) -> Self {
        Self {
            flare,
            owner,
            requester,
            asked,
        }
    }

    /// When the request stops living: [`ACCESS_REQUEST_LIFE`] after it
    /// was made.
    #[must_use]
    pub fn expires(&self) -> Timestamp {
        Timestamp::from_secs(self.asked.as_secs().saturating_add(ACCESS_REQUEST_LIFE))
    }

    /// Whether the request still lives at `now`: it does until its expiry
    /// and not from then on.
    #[must_use]
    pub fn lives_at(&self, now: Timestamp) -> bool {
        now < self.expires()
    }

    /// The UTC day the request was made on, as days since 1970.
    #[must_use]
    pub fn day(&self) -> u64 {
        self.asked.as_secs() / DAY
    }

    /// When the UTC day of the request started.
    #[must_use]
    pub fn day_start(&self) -> Timestamp {
        Timestamp::from_secs(self.day().saturating_mul(DAY))
    }
}

/// What a request to ask did.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Asked {
    /// The request was stored.
    Sent(AccessRequest),
    /// A live request of the same person on the same flare was held, so
    /// nothing was written. It holds that first request.
    AlreadySent(AccessRequest),
    /// The person already made [`MAX_NEW_REQUESTS_PER_DAY`] new requests
    /// on the UTC day of this one, so nothing was written.
    LimitReached,
}

impl Asked {
    /// The request the store holds after the ask: the new one or the
    /// first, and `None` when the day's limit stopped the ask.
    #[must_use]
    pub fn request(&self) -> Option<&AccessRequest> {
        match self {
            Self::Sent(request) | Self::AlreadySent(request) => Some(request),
            Self::LimitReached => None,
        }
    }
}

/// Live requests, newest first, at most [`MAX_LISTED_REQUESTS`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct RequestList {
    /// The requests, newest first and then by flare and requester.
    pub items: Vec<AccessRequest>,
    /// Whether more live requests exist than the list holds.
    pub more: bool,
}

impl RequestList {
    /// The list of `items` and whether `more` exist.
    #[must_use]
    pub fn new(items: Vec<AccessRequest>, more: bool) -> Self {
        Self { items, more }
    }

    /// The newest [`MAX_LISTED_REQUESTS`] of `requests`, newest first, and
    /// whether more exist.
    #[must_use]
    pub fn newest(mut requests: Vec<AccessRequest>) -> Self {
        requests.sort_by(newest_first);
        let more = requests.len() > MAX_LISTED_REQUESTS;
        requests.truncate(MAX_LISTED_REQUESTS);
        Self::new(requests, more)
    }
}

/// The order of a list: newest first, and then by flare and requester, so
/// two requests made in one second keep one order.
fn newest_first(a: &AccessRequest, b: &AccessRequest) -> std::cmp::Ordering {
    b.asked
        .as_secs()
        .cmp(&a.asked.as_secs())
        .then_with(|| a.flare.cmp(&b.flare))
        .then_with(|| a.requester.as_str().cmp(b.requester.as_str()))
}

#[cfg(test)]
mod tests;
