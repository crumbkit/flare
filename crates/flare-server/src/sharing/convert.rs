//! Turns flare-core's shares, activity and refusals into the contract's
//! bodies and codes.

use super::{BodyRefused, Refusal};
use flare_contract::{
    ActivityItem as WireItem, ApiCode, FlareRef, Format, GrantEntry, GrantRole, GrantState,
    GranteeKind, ListScope, ResponseRow, Role as WireRole, ShareCursor, ShareSummary, Shared,
    TeamManagedBy, TeamRole, TeamSummary, utc,
};
use flare_core::{
    ActivityItem, FlareError, Flared, Grantee, Group, IdentityKind, ListKey, ListedGrant,
    ManagedBy, ParseError, Person, RecipientError, ResponseActivity, Role, Share, ShareError,
    ShareId, ShareKind, Standing, TeamView, TeamsError, Timestamp,
};

/// The contract's format of the content that `share` holds.
pub(super) fn format_of(share: &Share) -> Format {
    match share.kind() {
        ShareKind::Html => Format::Html,
        _ => Format::Markdown,
    }
}

/// The summary of `share` for a caller with `role`.
pub(super) fn summary(share: &Share, role: WireRole) -> ShareSummary {
    ShareSummary {
        id: share.id().as_str().to_owned(),
        title: share.title().as_str().to_owned(),
        format: format_of(share),
        owner: share.owner().as_str().to_owned(),
        role,
        version: share.latest().get(),
        created: utc(share.created().as_secs()),
        comments: None,
    }
}

/// The contract's role for a grant's role.
pub(super) fn role(role: Role) -> WireRole {
    match role {
        Role::Admin => WireRole::Admin,
        _ => WireRole::Reader,
    }
}

/// The contract's role of a grant.
fn grant_role(role: Role) -> GrantRole {
    match role {
        Role::Admin => GrantRole::Admin,
        _ => GrantRole::Reader,
    }
}

/// The contract's role for a standing that opened a share.
pub(super) fn standing(standing: Standing) -> WireRole {
    match standing {
        Standing::Owner => WireRole::Owner,
        Standing::Admin => WireRole::Admin,
        _ => WireRole::Reader,
    }
}

/// The contract's activity item.
pub(super) fn item(item: &ActivityItem) -> Option<WireItem> {
    match item {
        ActivityItem::Response(response) => Some(response_item(response)),
        ActivityItem::Comment(comment) => super::comments::activity(comment),
        _ => None,
    }
}

fn response_item(item: &ResponseActivity) -> WireItem {
    WireItem::Response {
        flare: item.flare.as_str().to_owned(),
        response: item.response.id().as_str().to_owned(),
        title: item.response.title().as_str().to_owned(),
        format: format_of(&item.response),
        owner: item.response.owner().as_str().to_owned(),
        version: item.version.get(),
        at: utc(item.at.as_secs()),
        also: also(item),
    }
}

/// The other flares a response responds to that the caller can open.
fn also(item: &ResponseActivity) -> Vec<FlareRef> {
    item.also
        .iter()
        .map(|share| FlareRef {
            id: share.id().as_str().to_owned(),
            title: share.title().as_str().to_owned(),
        })
        .collect()
}

/// The contract's row of a response, whose comments section shows
/// `comments` top-level comments.
pub(super) fn response_row(item: &ResponseActivity, comments: u32) -> ResponseRow {
    ResponseRow {
        id: item.response.id().as_str().to_owned(),
        title: item.response.title().as_str().to_owned(),
        format: format_of(&item.response),
        owner: item.response.owner().as_str().to_owned(),
        version: item.version.get(),
        at: utc(item.at.as_secs()),
        also: also(item),
        comments,
    }
}

/// The code of a share service refusal. A refused share and a missing one
/// share a code, and so do a version and a grant that a caller cannot see.
pub(super) fn share_error(error: ShareError) -> ApiCode {
    match error {
        ShareError::NotFound | ShareError::VersionNotFound | ShareError::GrantNotFound => {
            ApiCode::ShareNotFound
        }
        ShareError::Forbidden | ShareError::OwnerCannotBeChanged => ApiCode::ShareForbidden,
        ShareError::GrantChanged => ApiCode::GrantChanged,
        ShareError::HeldThroughGroup => ApiCode::GrantThroughTeam,
        ShareError::TooManyGrants => ApiCode::TooManyGrants,
        ShareError::TooManyShares => ApiCode::TooManyShares,
        ShareError::TooManyVersions => ApiCode::TooManyVersions,
        ShareError::KindChanged => ApiCode::VersionKindChanged,
        ShareError::NoPerson(IdentityKind::Username) => ApiCode::NoUsername,
        ShareError::NoPerson(_) => ApiCode::NoVerifiedEmail,
        ShareError::TeamNotFound(_) => ApiCode::TeamNotFound,
        ShareError::EveryoneUnbounded => ApiCode::EveryoneUnbounded,
        _ => ApiCode::SharesUnavailable,
    }
}

/// The refusal for a [`FlareError`]. A partly finished share names the
/// share, so the owner can finish it with `flare grant`.
pub(super) fn flare_error(error: FlareError) -> Refusal {
    match error {
        FlareError::NotACreator => ApiCode::NotACreator.into(),
        FlareError::CreatorsUnavailable => ApiCode::CreatorsUnavailable.into(),
        FlareError::NotFound => ApiCode::ShareNotFound.into(),
        FlareError::TooManyFlares => ApiCode::TooManyFlares.into(),
        FlareError::PartlyShared {
            share,
            granted,
            cause,
        } => Refusal {
            code: ApiCode::PartlyShared,
            detail: Some(format!(
                "{granted} grants were written before this failed: {}",
                share_error(cause).title()
            )),
            share: Some(share.as_str().to_owned()),
            errors: Vec::new(),
            changed: Vec::new(),
            recipient: None,
        },
        FlareError::Share(ShareError::TeamNotFound(team)) => {
            team_not_found(&Group::Team(team).to_string())
        }
        FlareError::Share(error) => share_error(error).into(),
        FlareError::CommentNotFound => ApiCode::CommentNotFound.into(),
        FlareError::NotCommentAuthor => ApiCode::NotCommentAuthor.into(),
        FlareError::ReplyToReply => ApiCode::ReplyDepth.into(),
        FlareError::AnchorOnReply => ApiCode::AnchorOnReply.into(),
        FlareError::AnchorKind => ApiCode::AnchorKind.into(),
        FlareError::AnchorInvalid => ApiCode::AnchorInvalid.into(),
        FlareError::TooManyComments => ApiCode::TooManyComments.into(),
        FlareError::TooManyYourComments => ApiCode::TooManyYourComments.into(),
        FlareError::CursorNotFound => ApiCode::CursorNotFound.into(),
        FlareError::TooManyCursors => ApiCode::TooManyCursors.into(),
        FlareError::CommentsUnavailable => ApiCode::CommentsUnavailable.into(),
        FlareError::PastRecipientsUnavailable => ApiCode::PastRecipientsUnavailable.into(),
        _ => ApiCode::ActivityUnavailable.into(),
    }
}

/// The refusal of a team the caller is not in, or of a malformed team
/// name, naming the `with` identifier `sent` as the request sent it. A
/// missing team answers the same.
pub(super) fn team_not_found(sent: &str) -> Refusal {
    Refusal {
        recipient: Some(sent.into()),
        ..ApiCode::TeamNotFound.into()
    }
}

/// The refusal for a recipient that does not resolve.
pub(super) fn recipient_error(error: RecipientError, identifier: &str) -> Refusal {
    match error {
        RecipientError::NotAnAddress => Refusal {
            code: ApiCode::NotAnAddress,
            detail: Some(format!("{identifier} is not an email address")),
            share: None,
            errors: Vec::new(),
            changed: Vec::new(),
            recipient: Some(identifier.into()),
        },
        RecipientError::NotAUsername => Refusal {
            code: ApiCode::NotAUsername,
            detail: Some(format!("{identifier} is not a username")),
            share: None,
            errors: Vec::new(),
            changed: Vec::new(),
            recipient: Some(identifier.into()),
        },
        _ => ApiCode::RecipientsUnavailable.into(),
    }
}

/// The refusal for a title or content that its type refused: too large
/// for a document over the limit, and invalid otherwise.
pub(super) fn content_error(error: &ParseError) -> BodyRefused {
    match error {
        ParseError::TooLong {
            subject: flare_core::Subject::DocumentText,
            ..
        } => BodyRefused {
            code: ApiCode::ShareTooLarge,
            detail: None,
        },
        other => BodyRefused {
            code: ApiCode::ShareInvalid,
            detail: Some(other.to_string()),
        },
    }
}

/// The code of a teams service refusal.
pub(super) fn teams_error(error: TeamsError) -> ApiCode {
    match error {
        TeamsError::NotFound => ApiCode::TeamNotFound,
        TeamsError::Forbidden => ApiCode::TeamForbidden,
        TeamsError::OwnerCannotLeave => ApiCode::TeamOwnerCannotLeave,
        TeamsError::NotAMember => ApiCode::TeamNotAMember,
        TeamsError::NotACreator => ApiCode::TeamNotACreator,
        TeamsError::Taken => ApiCode::TeamNameTaken,
        TeamsError::TooManyMembers => ApiCode::TooManyMembers,
        TeamsError::TooManyOwned => ApiCode::TooManyTeamsOwned,
        TeamsError::TooManyJoined => ApiCode::TooManyTeamsJoined,
        TeamsError::ManagedElsewhere => ApiCode::TeamsManagedElsewhere,
        _ => ApiCode::TeamsUnavailable,
    }
}

/// The summary of `team` for the caller `caller`. A directory team has no
/// owner and no creation time, and its members are all `member`.
pub(super) fn team_summary(team: &TeamView, caller: &Person) -> TeamSummary {
    let (managed_by, role) = match team.managed_by() {
        ManagedBy::Flare { owner, created } => (
            TeamManagedBy::Flare {
                owner: owner.as_str().to_owned(),
                created: utc(created.as_secs()),
            },
            if owner == caller {
                TeamRole::Owner
            } else {
                TeamRole::Member
            },
        ),
        ManagedBy::Directory => (TeamManagedBy::Directory, TeamRole::Member),
    };
    TeamSummary {
        name: team.name().as_str().to_owned(),
        managed_by,
        role,
        members: u32::try_from(team.members()).unwrap_or(u32::MAX),
    }
}

/// What a listing shows in place of the name of a team that the caller
/// does not belong to. `*` cannot occur in a team's name.
const HIDDEN_TEAM: &str = "team:*";

/// The contract's entry for one listed grant.
pub(super) fn grant_entry(listed: &ListedGrant) -> GrantEntry {
    let grant = &listed.grant;
    let grantee = if listed.hidden {
        HIDDEN_TEAM.to_owned()
    } else {
        grant.grantee().principal_id().as_str().to_owned()
    };
    let kind = match grant.grantee() {
        Grantee::Team { .. } => GranteeKind::Team,
        Grantee::Everyone { .. } => GranteeKind::Everyone,
        Grantee::Person { .. } => GranteeKind::Person,
    };
    GrantEntry {
        grantee,
        kind,
        role: grant_role(grant.role()),
        state: if listed.dormant {
            GrantState::Dormant
        } else {
            GrantState::Active
        },
        granted_by: grant.granted_by().as_str().to_owned(),
        created: utc(grant.created().as_secs()),
        audience: grant
            .audience()
            .map(|audience| audience.as_str().to_owned()),
    }
}

/// The key after which a list continues, from a share cursor. A share id
/// that `ShareId` refuses is a cursor flare did not write.
pub(super) fn list_key(cursor: ShareCursor) -> Result<ListKey, Refusal> {
    let share = ShareId::try_from(cursor.share_hex().as_str())
        .map_err(|_| Refusal::from(ApiCode::SharesBadCursor))?;
    Ok(ListKey::new(Timestamp::from_secs(cursor.seconds()), share))
}

/// The text of the share cursor after `key` in the list of `scope`.
pub(super) fn share_cursor(scope: ListScope, key: &ListKey) -> Result<String, Refusal> {
    ShareCursor::from_hex(scope, key.created().as_secs(), key.share().as_str())
        .map(|cursor| cursor.to_string())
        .map_err(|_| ApiCode::SharesUnavailable.into())
}

/// The `Shared` body of what `share` or `grant` did, for the caller with
/// `role`.
pub(super) fn shared(flared: &Flared, role: WireRole) -> Shared {
    Shared {
        share: summary(&flared.share, role),
        granted: flared
            .granted
            .iter()
            .map(|email| email.as_str().to_owned())
            .chain(flared.groups.iter().map(ToString::to_string))
            .collect(),
        responds_to: flared
            .responds_to
            .iter()
            .map(|id| id.as_str().to_owned())
            .collect(),
    }
}
