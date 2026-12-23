//! [`Call`]: one request to the share API, parsed from its route, query
//! and body, and the parsers of the ids its path and query name.
//!
//! Each parser gives the refusal its route has always answered for a
//! malformed id: a share, a team, a comment or a token that does not
//! parse is a missing one, so a caller learns no more from a malformed id
//! than from one that names nothing, and a malformed cursor name is a bad
//! query.

use super::{Refusal, Scope};
use flare_contract::{
    ApiCode, CommentEdit, Cursor as ActivityCursor, GrantRequest, MembersRequest, NamedCursor,
    NewComment, ResponseCursor, RevokeRequest, SeenMarker, ShareRequest, TeamRequest,
    TransferRequest, VersionRequest,
};
use flare_core::{CommentId, CursorName, ListKey, ShareId, ShareVersion, TeamName, TokenId};

/// The share that `text` names; a malformed id is a missing share.
pub(crate) fn share_id(text: &str) -> Result<ShareId, Refusal> {
    ShareId::try_from(text).map_err(|_| ApiCode::ShareNotFound.into())
}

/// The team that `text` names; a malformed name is a missing team.
pub(crate) fn team_name(text: &str) -> Result<TeamName, Refusal> {
    TeamName::try_from(text).map_err(|_| ApiCode::TeamNotFound.into())
}

/// The comment that `text` names; a malformed id is a missing comment.
pub(crate) fn comment_id(text: &str) -> Result<CommentId, Refusal> {
    CommentId::try_from(text).map_err(|_| ApiCode::CommentNotFound.into())
}

/// The cursor name that `text` gives; a malformed one is a bad query.
pub(crate) fn cursor_name(text: &str) -> Result<CursorName, Refusal> {
    CursorName::try_from(text).map_err(|_| ApiCode::BadQuery.into())
}

/// The token that `text` names; a malformed id is a missing token.
pub(crate) fn token_id(text: &str) -> Result<TokenId, Refusal> {
    TokenId::try_from(text).map_err(|_| ApiCode::TokenNotFound.into())
}

/// The activity position that `text` gives; a malformed one is a bad
/// cursor.
pub(crate) fn activity_cursor(text: &str) -> Result<ActivityCursor, Refusal> {
    ActivityCursor::try_from(text).map_err(|_| ApiCode::BadCursor.into())
}

/// The responses cursor that `text` gives; a malformed one is a bad
/// responses cursor.
pub(crate) fn response_cursor(text: &str) -> Result<ResponseCursor, Refusal> {
    ResponseCursor::try_from(text).map_err(|_| ApiCode::ResponsesBadCursor.into())
}

/// One request to the share API, parsed from its route, query and body.
#[derive(Debug)]
pub(crate) enum Call {
    /// `POST /api/shares`.
    Create(ShareRequest),
    /// `GET /api/shares`, from the first entry or after a key.
    List {
        scope: Scope,
        after: Option<ListKey>,
        limit: usize,
        everyone: bool,
    },
    /// `GET /api/shares/{id}`, at a version or at the latest.
    Open(ShareId, Option<ShareVersion>),
    /// `POST /api/shares/{id}/versions`.
    Publish(ShareId, VersionRequest),
    /// `POST /api/grants/{id}`.
    Grant(ShareId, GrantRequest),
    /// `GET /api/grants/{id}`.
    ListGrants(ShareId),
    /// `DELETE /api/grants/{id}`.
    RevokeGrants(ShareId, RevokeRequest),
    /// `POST /api/teams`.
    CreateTeam(TeamRequest),
    /// `GET /api/teams`.
    ListTeams,
    /// `GET /api/teams/{name}`.
    ShowTeam(TeamName),
    /// `DELETE /api/teams/{name}`.
    DeleteTeam(TeamName),
    /// `PUT /api/teams/{name}/owner`.
    TransferTeam(TeamName, TransferRequest),
    /// `POST /api/teams/{name}/members`.
    AddMembers(TeamName, MembersRequest),
    /// `DELETE /api/teams/{name}/members`.
    RemoveMembers(TeamName, MembersRequest),
    /// `GET /api/activity`.
    Activity {
        flares: Vec<ShareId>,
        since: Option<ActivityCursor>,
        since_last: Option<CursorName>,
        limit: usize,
    },
    /// `GET /api/shares/{id}/responses`.
    Responses {
        flare: ShareId,
        before: Option<ResponseCursor>,
        limit: usize,
    },
    /// `GET /api/comments`.
    Comments(ShareId),
    /// `POST /api/comments`.
    Post(NewComment),
    /// `PATCH /api/comments/{id}`.
    Edit(CommentId, CommentEdit),
    /// `DELETE /api/comments/{id}`.
    Delete(CommentId),
    /// `GET /api/cursors/{name}`.
    Cursor(CursorName),
    /// `PUT /api/cursors/{name}`.
    SaveCursor(CursorName, NamedCursor),
    /// `DELETE /api/tokens/{id}`.
    Revoke(TokenId),
    /// `GET /api/search`, with its query text, the most results and
    /// whether to search the shares open to everyone signed in.
    Search {
        text: String,
        limit: usize,
        everyone: bool,
    },
    /// `GET /api/search/fields`.
    SearchFields,
    /// `GET /api/inbox`.
    Inbox,
    AccessRequests,
    /// `PUT /api/seen/{id}`.
    Seen(ShareId, SeenMarker),
    /// `GET /api/recipients`: the caller's past recipients whose
    /// identifier contains `like`, at most `limit` of them.
    Recipients {
        like: String,
        limit: usize,
    },
    /// `DELETE /api/recipients/{person}`, with the person as the path
    /// names it, still percent-encoded.
    Forget(String),
}
