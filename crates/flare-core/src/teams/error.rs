//! [`TeamsError`], why the [`Teams`](super::Teams) service refused a request.

use super::store::TeamStoreError;

/// Why the [`Teams`](super::Teams) service refused a request. No variant
/// holds an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TeamsError {
    /// The team does not exist, is deleted, or the caller is not a member.
    /// The three give the same answer.
    #[error("no such team")]
    NotFound,
    /// The caller is a member and only the owner may make the change.
    #[error("only the team's owner may make this change")]
    Forbidden,
    /// The team's owner tried to leave it. The owner stays a member while
    /// the team exists and deletes the team instead.
    #[error("the team's owner cannot leave the team")]
    OwnerCannotLeave,
    /// The caller is not one of the deployment's creators.
    #[error("only the deployment's creators may create a team")]
    NotACreator,
    /// A team has the name, active or being deleted.
    #[error("a team with this name exists")]
    Taken,
    /// The person a transfer names is not a member of the team.
    #[error("the new owner must be a member of the team")]
    NotAMember,
    /// The team has [`MAX_MEMBERS`](super::MAX_MEMBERS) members.
    #[error("the team has as many members as one team may have")]
    TooManyMembers,
    /// The caller owns [`MAX_TEAMS_OWNED`](super::MAX_TEAMS_OWNED) active teams.
    #[error("the caller owns as many teams as one person may")]
    TooManyOwned,
    /// The person belongs to [`MAX_TEAMS_JOINED`](super::MAX_TEAMS_JOINED) teams.
    #[error("the person belongs to as many teams as one person may")]
    TooManyJoined,
    /// The deployment manages its teams elsewhere, such as in its
    /// directory, and flare cannot change them.
    #[error("this deployment manages its teams elsewhere")]
    ManagedElsewhere,
    /// The team store could not answer. After a write the outcome is
    /// unknown.
    #[error("the team store is unavailable")]
    Unavailable,
}

impl From<TeamStoreError> for TeamsError {
    fn from(error: TeamStoreError) -> Self {
        match error {
            TeamStoreError::Taken => Self::Taken,
            TeamStoreError::NotFound => Self::NotFound,
            TeamStoreError::Full => Self::TooManyMembers,
            TeamStoreError::Unavailable => Self::Unavailable,
        }
    }
}
