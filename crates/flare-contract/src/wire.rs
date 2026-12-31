//! The bodies that the JSON API's routes take and answer.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

mod comments;
mod document;

pub use comments::{
    Anchor, Comment, CommentEdit, CommentOrReply, CommentThread, NewComment, Reply,
};
pub use document::{DocumentBody, RenderedDocument};

/// The markup of a share's content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    /// Markdown, which every deployment serves.
    Markdown,
    /// An uploaded HTML file, which a deployment with a content host serves
    /// in a sandboxed frame. It travels as a multipart upload, never as the
    /// JSON `content` field.
    Html,
}

/// What the caller is to a share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// The caller owns it.
    Owner,
    /// The caller holds an Admin grant.
    Admin,
    /// The caller holds a Reader grant.
    Reader,
}

/// `POST /api/shares`: a new share.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShareRequest {
    /// The title, 1 to 200 bytes.
    pub title: String,
    /// The markup of `content`.
    pub format: Format,
    /// The Markdown, at most 256 KiB. An HTML share sends it empty and puts the
    /// file in the form's `html` part.
    pub content: String,
    /// Who to share with: each an identifier that the deployment resolves,
    /// which by default is an email address, or `team:<name>` for a team
    /// the caller belongs to, or `everyone`.
    #[serde(default)]
    pub with: Vec<String>,
    /// The ids of the flares this share responds to.
    #[serde(default)]
    pub re: Vec<String>,
}

/// `POST /api/shares/{id}/versions`: the next version of a share, which
/// only its owner may publish. A new version changes the content and
/// nothing else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VersionRequest {
    /// The markup of `content`.
    pub format: Format,
    /// The Markdown, at most 256 KiB. An HTML share sends it empty and puts the
    /// file in the form's `html` part.
    pub content: String,
}

/// `POST /api/grants/{id}`: more people, teams or everyone, or more flares
/// the share responds to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GrantRequest {
    /// Who to share with: each a person's identifier, `team:<name>` for a
    /// team the caller belongs to, or `everyone`.
    #[serde(default)]
    pub with: Vec<String>,
    /// The ids of more flares the share responds to. Only its owner names
    /// them.
    #[serde(default)]
    pub re: Vec<String>,
}

/// One share as a list or a reply shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ShareSummary {
    /// The share's id.
    pub id: String,
    /// The title.
    pub title: String,
    /// The markup.
    pub format: Format,
    /// The owner's identifier.
    pub owner: String,
    /// What the caller is to the share.
    pub role: Role,
    /// The latest version.
    pub version: u32,
    /// When the share was created, in RFC 3339 UTC.
    pub created: String,
    /// How many live comments and replies the flare holds. Only an opened
    /// share carries it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comments: Option<u32>,
}

/// `GET /api/shares/{id}?version=n`: version `n` of a share the caller can
/// open, or its latest version without `n`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpenedShare {
    /// The share, whose `version` is its latest.
    pub share: ShareSummary,
    /// The number of the version whose content this answer holds.
    pub version: u32,
    /// That version's content.
    pub content: String,
}

/// The answer to `DELETE /api/shares/{id}`: what the delete removed. A
/// delete that had not ended when the server answered goes on in the
/// server, and answers `finished: false` with counts of 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ShareDeleted {
    /// The share's id.
    pub id: String,
    /// The stored items that the delete removed, the share's own item
    /// included.
    pub items_deleted: u64,
    /// The share's files that the delete removed.
    pub files_deleted: u64,
    /// Whether the delete ended before the answer.
    pub finished: bool,
}

/// The answer to `POST /api/shares` and `POST /api/grants/{id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Shared {
    /// The share.
    pub share: ShareSummary,
    /// The addresses, `team:<name>` and `everyone` granted Reader by this
    /// request.
    pub granted: Vec<String>,
    /// The flares the share responds to that this request named.
    pub responds_to: Vec<String>,
}

/// `GET /api/shares?scope=mine|with-me&limit=N&cursor=<cursor>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ShareList {
    /// The shares, newest first.
    pub items: Vec<ShareSummary>,
    /// Whether more shares follow this page; true exactly when `next` is
    /// present.
    pub more: bool,
    /// The cursor to pass as `cursor` for the page that follows, present
    /// only when more shares follow. A page can hold fewer than `limit`
    /// shares and still name one, when a share granted to the caller no
    /// longer exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// A flare that a response also responds to, which the caller can open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FlareRef {
    /// The flare's id.
    pub id: String,
    /// Its title.
    pub title: String,
}

/// One item of the activity feed, tagged by `kind`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "lowercase")]
#[non_exhaustive]
pub enum ActivityItem {
    /// A share that responds to a flare with `--re`.
    Response {
        /// The flare it responds to.
        flare: String,
        /// The id of the response: the flare that answers `flare`.
        response: String,
        /// Its title.
        title: String,
        /// Its markup.
        format: Format,
        /// Its owner's identifier.
        owner: String,
        /// The version of the flare it responds to.
        version: u32,
        /// When it named the flare, in RFC 3339 UTC.
        at: String,
        /// The other flares it responds to that the caller can open.
        also: Vec<FlareRef>,
    },
    /// A comment on a flare.
    Comment {
        /// The flare.
        flare: String,
        /// The comment's id.
        comment: String,
        /// The identifier of the person who wrote it.
        by: String,
        /// Its text.
        body: String,
        /// When it was written, in RFC 3339 UTC.
        at: String,
    },
    /// A reply to a comment.
    Reply {
        /// The flare.
        flare: String,
        /// The reply's id.
        comment: String,
        /// The comment it answers.
        parent: String,
        /// The identifier of the person who wrote it.
        by: String,
        /// Its text.
        body: String,
        /// When it was written, in RFC 3339 UTC.
        at: String,
    },
    /// A comment or reply whose author changed its text.
    Edited {
        /// The flare.
        flare: String,
        /// The comment's id.
        comment: String,
        /// The comment a reply answers; none for a comment.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent: Option<String>,
        /// The identifier of the person who wrote it.
        by: String,
        /// Its text now.
        body: String,
        /// When it changed, in RFC 3339 UTC.
        at: String,
    },
    /// A comment or reply whose author deleted it.
    Deleted {
        /// The flare.
        flare: String,
        /// The comment's id.
        comment: String,
        /// The comment a reply answers; none for a comment.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent: Option<String>,
        /// The identifier of the person who wrote it.
        by: String,
        /// When it was deleted, in RFC 3339 UTC.
        at: String,
    },
}

/// One share that responds to a flare, as the flare's page lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ResponseRow {
    /// The response's id.
    pub id: String,
    /// Its title.
    pub title: String,
    /// Its markup.
    pub format: Format,
    /// Its owner's identifier.
    pub owner: String,
    /// The version of the flare it responds to.
    pub version: u32,
    /// When it named the flare, in RFC 3339 UTC.
    pub at: String,
    /// The other flares it responds to that the caller can open.
    pub also: Vec<FlareRef>,
    /// How many top-level comments its own comments section shows.
    pub comments: u32,
}

/// `GET /api/shares/{id}/responses?before=<cursor>&limit=N`: the shares
/// that respond to a flare and that the caller can open, newest first. A
/// response the caller cannot open is left out with no count and no gap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ResponseList {
    /// The flare's id.
    pub flare: String,
    /// The responses, newest first.
    pub items: Vec<ResponseRow>,
    /// The cursor to pass as `before` for the page that follows, present
    /// only when more responses may follow. A page can hold fewer than
    /// `limit` responses and still name one, when the call read past many
    /// responses the caller cannot open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
}

/// `GET` and `PUT /api/cursors/{name}`: a named position in the activity
/// feed, kept for the caller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NamedCursor {
    /// The activity cursor. A `PUT` moves the saved one only when this is
    /// further on, and the answer holds the cursor saved.
    pub cursor: String,
}

/// `GET /api/activity?flare=<id>&since=<cursor>&since_last=<name>&limit=N`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ActivityPage {
    /// The items, oldest first.
    pub items: Vec<ActivityItem>,
    /// The cursor to pass as `since` next time.
    pub cursor: String,
    /// Whether more items follow the cursor now.
    pub more: bool,
}

/// `POST /api/tokens/exchange`: a login code for a token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExchangeRequest {
    /// The one-use code the browser handed to the CLI.
    pub code: String,
    /// The token's label, such as the name of the Mac.
    pub label: String,
}

/// The answer to an exchange. The token appears here once and nowhere
/// else; the server keeps only its digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TokenIssued {
    /// The token's id, which `flare logout` revokes.
    pub id: String,
    /// The bearer token.
    pub token: String,
    /// The address it authenticates as.
    pub owner: String,
    /// Its label.
    pub label: String,
    /// When it stops working, in RFC 3339 UTC.
    pub expires: String,
}
