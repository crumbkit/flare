//! Whether a stored item's key names a share where a share id goes.
//!
//! The last step of a delete scans the table for every key that contains
//! the share's id. A key can also contain the id inside text that a person
//! chose, such as an address, a team name, a cursor name or a comment key,
//! and such an item belongs to someone else. The step deletes only the
//! items whose key shape puts the id in a share id's place.

use crate::dynamodb::access;
use crate::dynamodb::keys::{
    self, INDEX_ENTRY_PREFIX, INDEX_MARKER_PREFIX, Key, PAIR_PREFIX, TIME_DIGITS,
    comment_partition, entry_of, response_partition, share_partition,
};
use flare_core::ShareId;

/// Whether `key` names `share` in a share id's place: the key is in one of
/// the share's own partitions, or its sort key names the share in a
/// partition whose items each name one share.
pub(super) fn names_share(key: &Key, share: &ShareId) -> bool {
    let own = [
        share_partition(share),
        comment_partition(share),
        response_partition(share),
        keys::flare_partition(share),
        access::flare_partition(share),
    ];
    if own.contains(&key.pk) {
        return true;
    }
    let tag = key
        .pk
        .split_once('#')
        .map_or(key.pk.as_str(), |(tag, _)| tag);
    let sk = key.sk.as_str();
    match tag {
        // An owner's, a person's, a team's or everyone's list entry.
        "OWN" | "TO" | "TEAM" | "EVERYONE" => entry_of(sk).is_some_and(|(_, id)| id == *share),
        "ACT" => activity_names(sk, share),
        "SEEN" => sk.strip_prefix("F#").is_some_and(|id| is(id, share)),
        "RESP" => sk.strip_prefix(PAIR_PREFIX).is_some_and(|id| is(id, share)),
        "ASKOF" => request_entry_names(sk, share),
        _ => false,
    }
}

/// `text` is the id of `share`.
fn is(text: &str, share: &ShareId) -> bool {
    ShareId::try_from(text).is_ok_and(|id| id == *share)
}

/// An activity entry `A#<flare>#<position>` on the share, or a marker
/// `R#<response>#<flare>` whose response or flare is the share.
fn activity_names(sk: &str, share: &ShareId) -> bool {
    if let Some(rest) = sk.strip_prefix(INDEX_ENTRY_PREFIX) {
        return rest.split_once('#').is_some_and(|(flare, position)| {
            is(flare, share) && !position.is_empty() && position.bytes().all(|b| b.is_ascii_digit())
        });
    }
    sk.strip_prefix(INDEX_MARKER_PREFIX)
        .and_then(|rest| rest.split_once('#'))
        .is_some_and(|(response, flare)| {
            let (response, flare) = (ShareId::try_from(response), ShareId::try_from(flare));
            matches!((response, flare), (Ok(response), Ok(flare)) if response == *share || flare == *share)
        })
}

/// An owner's request entry `A#<inverted time>#<flare>#<requester>` on
/// the share, whose time is 20 digits as in a list entry.
fn request_entry_names(sk: &str, share: &ShareId) -> bool {
    sk.strip_prefix("A#")
        .map(|rest| rest.splitn(3, '#').collect::<Vec<_>>())
        .is_some_and(|parts| match parts.as_slice() {
            [time, flare, _] => {
                time.len() == TIME_DIGITS
                    && time.bytes().all(|b| b.is_ascii_digit())
                    && is(flare, share)
            }
            _ => false,
        })
}

#[cfg(test)]
mod tests;
