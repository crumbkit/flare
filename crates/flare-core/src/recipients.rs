//! Past recipients: the people one granter has shared with, which the
//! sharing dialog suggests when that granter picks people again.
//!
//! flare keeps no directory of a deployment's people. Each granter has
//! their own list instead, written when a grant to a person succeeds, and
//! only that granter reads it. A team grant, an everyone grant and the
//! owner grant that `--re` writes are not recorded.

use crate::person::Person;
use crate::time::Timestamp;

/// The most people one granter's list holds. A record of a new person into
/// a full list removes the person shared with least recently in the same
/// write.
pub const MAX_RECIPIENTS: usize = 200;

/// The longest text, in bytes, that a search of a granter's list matches
/// against each identifier: the longest email address.
pub const MAX_RECIPIENT_QUERY: usize = 254;

/// The most past recipients one search answers.
pub const MAX_SUGGESTED: usize = 20;

/// The past recipients one search answers when it names no limit.
pub const DEFAULT_SUGGESTED: usize = 8;

/// One person in a granter's list.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PastRecipient {
    /// The person, as the deployment names people: an address or a
    /// username.
    pub person: Person,
    /// When the granter last shared a flare with them.
    pub last_shared: Timestamp,
    /// How many times the granter has shared a flare with them.
    pub shares: u32,
}

impl PastRecipient {
    /// `person`, last shared with at `last_shared`, `shares` times.
    #[must_use]
    pub fn new(person: Person, last_shared: Timestamp, shares: u32) -> Self {
        Self {
            person,
            last_shared,
            shares,
        }
    }
}

/// Sorts `list` most recently shared first, then most shared, then by
/// identifier, which is the order every store answers in.
pub fn most_recent_first(list: &mut [PastRecipient]) {
    list.sort_by(|one, two| {
        two.last_shared
            .cmp(&one.last_shared)
            .then(two.shares.cmp(&one.shares))
            .then_with(|| one.person.as_str().cmp(two.person.as_str()))
    });
}

#[cfg(test)]
mod tests;
