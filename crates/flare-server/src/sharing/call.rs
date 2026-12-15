//! [`Call`]: one request to the share API, parsed from its route, query
//! and body.

use super::Scope;
use flare_contract::{
    CommentEdit, GrantRequest, MembersRequest, NamedCursor, NewComment, RevokeRequest, SeenMarker,
    ShareRequest, TeamRequest, TransferRequest, VersionRequest,
};
use flare_core::{ListKey, ShareVersion};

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
    Open(String, Option<ShareVersion>),
    /// `POST /api/shares/{id}/versions`.
    Publish(String, VersionRequest),
    /// `POST /api/grants/{id}`.
    Grant(String, GrantRequest),
    /// `GET /api/grants/{id}`.
    ListGrants(String),
    /// `DELETE /api/grants/{id}`.
    RevokeGrants(String, RevokeRequest),
    /// `POST /api/teams`.
    CreateTeam(TeamRequest),
    /// `GET /api/teams`.
    ListTeams,
    /// `GET /api/teams/{name}`.
    ShowTeam(String),
    /// `DELETE /api/teams/{name}`.
    DeleteTeam(String),
    /// `PUT /api/teams/{name}/owner`.
    TransferTeam(String, TransferRequest),
    /// `POST /api/teams/{name}/members`.
    AddMembers(String, MembersRequest),
    /// `DELETE /api/teams/{name}/members`.
    RemoveMembers(String, MembersRequest),
    /// `GET /api/activity`.
    Activity {
        flares: Vec<String>,
        since: Option<String>,
        since_last: Option<String>,
        limit: usize,
    },
    /// `GET /api/shares/{id}/responses`.
    Responses {
        flare: String,
        before: Option<String>,
        limit: usize,
    },
    /// `GET /api/comments`.
    Comments(String),
    /// `POST /api/comments`.
    Post(NewComment),
    /// `PATCH /api/comments/{id}`.
    Edit(String, CommentEdit),
    /// `DELETE /api/comments/{id}`.
    Delete(String),
    /// `GET /api/cursors/{name}`.
    Cursor(String),
    /// `PUT /api/cursors/{name}`.
    SaveCursor(String, NamedCursor),
    /// `DELETE /api/tokens/{id}`.
    Revoke(String),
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
    Seen(String, SeenMarker),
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
