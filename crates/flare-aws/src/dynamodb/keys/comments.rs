//! The keys of comments, their events, key slots and counts, of a
//! person's cursors, and of a person's count of new access requests on one
//! day.

use super::{
    CURSOR_PREFIX, Key, comment_partition, comment_sort_key, cursor_partition, event_sort_key,
};
use flare_core::{CommentId, CommentKey, CursorName, Position, PrincipalId, ShareId};

impl Key {
    /// The item that says which flare and position hold a comment.
    pub(crate) fn comment_pointer(id: &CommentId) -> Self {
        Self::new(format!("CMT#{}", id.as_str()), "CMT")
    }

    /// The comment created at `position`, under its flare's comment
    /// partition.
    pub(crate) fn comment(flare: &ShareId, position: Position) -> Self {
        Self::new(comment_partition(flare), comment_sort_key(position))
    }

    /// The event at `position`, under the flare's comment partition.
    pub(crate) fn comment_event(flare: &ShareId, position: Position) -> Self {
        Self::new(comment_partition(flare), event_sort_key(position))
    }

    /// The slot that names the comment one author sent with one key. The
    /// key, which holds no `#`, is the sort key's variable last part.
    pub(crate) fn comment_key(flare: &ShareId, author: &PrincipalId, key: &CommentKey) -> Self {
        Self::new(
            comment_partition(flare),
            format!("K#{}#{}", author.as_str(), key.as_str()),
        )
    }

    /// The number of comments and replies of a flare.
    pub(crate) fn comment_count(flare: &ShareId) -> Self {
        Self::new(comment_partition(flare), "N")
    }

    /// The number of comments and replies one author wrote on a flare:
    /// `CMTF#<flare>` / `N#<author>`.
    pub(crate) fn comment_author_count(flare: &ShareId, author: &PrincipalId) -> Self {
        Self::new(comment_partition(flare), format!("N#{}", author.as_str()))
    }

    /// The number of new access requests one person made on the UTC day
    /// `day`, counted in days since 1970: `ASKBY#<requester>` /
    /// `D#<yyyymmdd>`.
    pub(crate) fn asks_by(requester: &PrincipalId, day: u64) -> Self {
        Self::new(
            format!("ASKBY#{}", requester.as_str()),
            format!("D#{}", yyyymmdd(day)),
        )
    }

    /// A person's cursor.
    pub(crate) fn cursor(owner: &PrincipalId, name: &CursorName) -> Self {
        Self::new(
            cursor_partition(owner),
            format!("{CURSOR_PREFIX}{}", name.as_str()),
        )
    }

    /// The number of a person's cursors.
    pub(crate) fn cursor_count(owner: &PrincipalId) -> Self {
        Self::new(cursor_partition(owner), "COUNT")
    }
}

/// The UTC date of `day`, counted in days since 1970, as eight digits such
/// as `20261223`. It follows the civil calendar's rule for each 400-year
/// era, as Howard Hinnant's `civil_from_days` does.
pub(crate) fn yyyymmdd(day: u64) -> String {
    let shifted = day.saturating_add(719_468);
    let era = shifted / 146_097;
    let of_era = shifted % 146_097;
    let year_of_era = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let day_of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day_of_month = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!("{year:04}{month:02}{day_of_month:02}")
}
