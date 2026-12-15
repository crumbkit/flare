//! The in-memory [`UsageCounts`], which counts what clones of the memory
//! share, grant, comment, response and team stores hold.

use super::{
    MemoryCommentStore, MemoryGrantStore, MemoryResponseStore, MemoryShareStore, MemoryTeamStore,
};
use crate::usage::{Budget, Tally, Usage, UsageCounts, UsageError, Weeks};

/// A [`UsageCounts`] over memory stores. It holds clones, which read the
/// same state as the stores a test hands to the API, so a count sees every
/// write the API made.
#[derive(Debug, Clone)]
pub struct MemoryUsage {
    shares: MemoryShareStore,
    grants: MemoryGrantStore,
    comments: MemoryCommentStore,
    responses: MemoryResponseStore,
    teams: MemoryTeamStore,
}

impl MemoryUsage {
    /// Counts over the state of these stores.
    #[must_use]
    pub fn new(
        shares: &MemoryShareStore,
        grants: &MemoryGrantStore,
        comments: &MemoryCommentStore,
        responses: &MemoryResponseStore,
        teams: &MemoryTeamStore,
    ) -> Self {
        Self {
            shares: shares.clone(),
            grants: grants.clone(),
            comments: comments.clone(),
            responses: responses.clone(),
            teams: teams.clone(),
        }
    }
}

impl UsageCounts for MemoryUsage {
    async fn count(&self, weeks: &Weeks, budget: &Budget) -> Result<Usage, UsageError> {
        let mut tally = Tally::new(weeks, budget);
        tally.read(0)?;
        self.shares.tally(&mut tally)?;
        self.grants.tally(&mut tally)?;
        self.comments.tally(&mut tally)?;
        self.responses.tally(&mut tally)?;
        self.teams.tally(&mut tally)?;
        Ok(tally.finish())
    }
}
