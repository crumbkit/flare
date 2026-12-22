//! [`UsageCounts`], the aggregate counts that a deployment's usage page
//! shows, and [`Tally`], which every implementation feeds.
//!
//! A count reads every share, version, everyone grant, comment, response
//! link and team that the stores hold, and returns only whole numbers. The
//! owners that the distinct counts need sit in sets inside the [`Tally`],
//! and only their sizes leave it, so a [`Usage`] names no person, team,
//! share or title.
//!
//! A count stops with an error, and never returns a partial number, once
//! it has read more items than its [`Budget`] allows or once the budget's
//! deadline has passed.

use crate::{PrincipalId, ShareId, Timestamp};
use std::collections::HashSet;
use std::time::Instant;

/// The weeks that the usage page shows: the last 12 complete weeks.
pub const USAGE_WEEKS: usize = 12;

/// The most items one count reads. Reading more fails the count.
pub const MAX_USAGE_ITEMS: u64 = 500_000;

/// Seconds in a day.
const DAY: u64 = 24 * 60 * 60;

/// Seconds in a week.
const WEEK: u64 = 7 * DAY;

/// A run of complete weeks, each Monday 00:00 to Sunday 23:59:59 in UTC,
/// that ends where the week holding a given moment starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weeks {
    /// The start of the first week, a Monday at 00:00 UTC.
    first: Timestamp,
    /// How many weeks.
    count: usize,
}

impl Weeks {
    /// The `count` complete weeks before the week that holds `now`.
    #[must_use]
    pub fn before(now: Timestamp, count: usize) -> Self {
        let days = now.as_secs() / DAY;
        // 1 January 1970 was a Thursday, three days after a Monday.
        let monday = (days - (days + 3) % 7) * DAY;
        let span = u64::try_from(count)
            .unwrap_or(u64::MAX)
            .saturating_mul(WEEK);
        Self {
            first: Timestamp::from_secs(monday.saturating_sub(span)),
            count,
        }
    }

    /// The start of each week, oldest first.
    pub fn starts(&self) -> impl Iterator<Item = Timestamp> + '_ {
        (0..self.count).map(|index| {
            let offset = u64::try_from(index)
                .unwrap_or(u64::MAX)
                .saturating_mul(WEEK);
            Timestamp::from_secs(self.first.as_secs().saturating_add(offset))
        })
    }

    /// How many weeks.
    #[must_use]
    pub fn len(&self) -> usize {
        self.count
    }

    /// Whether the run holds no week.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The index of the week that holds `at`, or `None` when no week does.
    #[must_use]
    pub fn index(&self, at: Timestamp) -> Option<usize> {
        let since = at.as_secs().checked_sub(self.first.as_secs())?;
        let index = usize::try_from(since / WEEK).ok()?;
        (index < self.count).then_some(index)
    }
}

/// What one count may spend: a deadline and a number of items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    deadline: Instant,
    items: u64,
}

impl Budget {
    /// A count that must finish by `deadline` and read at most `items`
    /// items.
    #[must_use]
    pub fn new(deadline: Instant, items: u64) -> Self {
        Self { deadline, items }
    }

    /// The most items the count may read.
    #[must_use]
    pub fn items(&self) -> u64 {
        self.items
    }

    /// Whether the deadline has passed. This is the one place a count
    /// reads the monotonic clock.
    #[must_use]
    pub fn passed(&self) -> bool {
        crate::clock::instant() >= self.deadline
    }
}

/// The counts of one week.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeekCount {
    /// The week's Monday at 00:00 UTC.
    pub start: Timestamp,
    /// Shares created in the week.
    pub documents: u64,
    /// Distinct owners of the shares created in the week.
    pub sharers: u64,
}

/// The counts the usage page shows. No field names a person, team, share
/// or title.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Usage {
    /// Shares that exist, whatever their version.
    pub documents: u64,
    /// Every version of every share, the first included.
    pub versions: u64,
    /// Distinct owners of the shares that exist.
    pub sharers: u64,
    /// Shares with a grant to everyone.
    pub everyone: u64,
    /// Comments that exist, replies included, and not deleted.
    pub comments: u64,
    /// Shares linked as a response to another share.
    pub responses: u64,
    /// Teams that exist and are active.
    pub teams: u64,
    /// Each week of the count's [`Weeks`], oldest first.
    pub weeks: Vec<WeekCount>,
}

/// Why a count failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum UsageError {
    /// A store did not answer.
    #[error("a store did not answer")]
    Unavailable,
    /// The count's deadline passed before it finished.
    #[error("the count did not finish by its deadline")]
    Deadline,
    /// The count read more items than its budget allows.
    #[error("the count read more items than its budget allows")]
    TooManyItems,
}

/// Counts the stores' contents for the usage page.
pub trait UsageCounts: Send + Sync {
    /// Reads every item the counts need and returns the counts, with one
    /// week count for each of `weeks`.
    ///
    /// # Errors
    ///
    /// Returns [`UsageError::Unavailable`] when a store does not answer,
    /// and [`UsageError::Deadline`] or [`UsageError::TooManyItems`] when
    /// the count passes `budget`.
    fn count(
        &self,
        weeks: &Weeks,
        budget: &Budget,
    ) -> impl Future<Output = Result<Usage, UsageError>> + Send;
}

/// The running counts of one count. An implementation reports each item it
/// reads with [`Tally::read`] and each thing it finds with the other
/// methods, then calls [`Tally::finish`].
#[derive(Debug)]
pub struct Tally<'a> {
    weeks: &'a Weeks,
    budget: &'a Budget,
    read: u64,
    documents: u64,
    versions: u64,
    owners: HashSet<PrincipalId>,
    everyone: u64,
    comments: u64,
    responses: HashSet<ShareId>,
    teams: u64,
    week_documents: Vec<u64>,
    week_owners: Vec<HashSet<PrincipalId>>,
}

impl<'a> Tally<'a> {
    /// An empty tally over `weeks`, spending `budget`.
    #[must_use]
    pub fn new(weeks: &'a Weeks, budget: &'a Budget) -> Self {
        Self {
            weeks,
            budget,
            read: 0,
            documents: 0,
            versions: 0,
            owners: HashSet::new(),
            everyone: 0,
            comments: 0,
            responses: HashSet::new(),
            teams: 0,
            week_documents: vec![0; weeks.len()],
            week_owners: vec![HashSet::new(); weeks.len()],
        }
    }

    /// Records that `items` more items were read.
    ///
    /// # Errors
    ///
    /// Returns [`UsageError::TooManyItems`] once the reads pass the
    /// budget's items, and [`UsageError::Deadline`] once its deadline has
    /// passed.
    pub fn read(&mut self, items: u64) -> Result<(), UsageError> {
        self.read = self.read.saturating_add(items);
        if self.read > self.budget.items() {
            return Err(UsageError::TooManyItems);
        }
        if self.budget.passed() {
            return Err(UsageError::Deadline);
        }
        Ok(())
    }

    /// A share of `owner`, created at `created`.
    pub fn share(&mut self, owner: &PrincipalId, created: Timestamp) {
        self.documents = self.documents.saturating_add(1);
        if !self.owners.contains(owner) {
            self.owners.insert(owner.clone());
        }
        if let Some(index) = self.weeks.index(created) {
            if let Some(documents) = self.week_documents.get_mut(index) {
                *documents = documents.saturating_add(1);
            }
            if let Some(owners) = self.week_owners.get_mut(index) {
                owners.insert(owner.clone());
            }
        }
    }

    /// `count` versions of shares.
    pub fn versions(&mut self, count: u64) {
        self.versions = self.versions.saturating_add(count);
    }

    /// A share with a grant to everyone.
    pub fn everyone(&mut self) {
        self.everyone = self.everyone.saturating_add(1);
    }

    /// A comment or reply that is not deleted.
    pub fn comment(&mut self) {
        self.comments = self.comments.saturating_add(1);
    }

    /// A link from `response` to a flare. A response linked to several
    /// flares counts once.
    pub fn response(&mut self, response: &ShareId) {
        if !self.responses.contains(response) {
            self.responses.insert(response.clone());
        }
    }

    /// An active team.
    pub fn team(&mut self) {
        self.teams = self.teams.saturating_add(1);
    }

    /// The counts.
    #[must_use]
    pub fn finish(self) -> Usage {
        let weeks = self
            .weeks
            .starts()
            .zip(self.week_documents)
            .zip(self.week_owners)
            .map(|((start, documents), owners)| WeekCount {
                start,
                documents,
                sharers: count(owners.len()),
            })
            .collect();
        Usage {
            documents: self.documents,
            versions: self.versions,
            sharers: count(self.owners.len()),
            everyone: self.everyone,
            comments: self.comments,
            responses: count(self.responses.len()),
            teams: self.teams,
            weeks,
        }
    }
}

/// A set's size as a count.
fn count(size: usize) -> u64 {
    u64::try_from(size).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests;
