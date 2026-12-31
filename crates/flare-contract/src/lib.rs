//! The request, response and problem types of flare's JSON API, which the
//! server answers with and the `flare` command reads, and their JSON
//! Schema.
//!
//! `schema/flare-api.schema.json` at the repository root commits the
//! schema that [`schema::generate`] writes, and a test fails when the two
//! differ, so a client cannot drift from the server unseen.

mod access;
mod cursor;
mod groups;
mod inbox;
mod login;
mod problem;
mod recipients;
pub mod schema;
mod search;
mod time;
mod usage;
mod wire;

pub use access::{AccessRequestList, AccessRequestRow};
pub use cursor::{Cursor, CursorError, ListScope, ResponseCursor, ShareCursor};
pub use groups::{
    GrantEntry, GrantList, GrantRole, GrantState, GranteeKind, MembersChanged, MembersRequest,
    RevokeRequest, Revoked, TeamDeleted, TeamList, TeamManagedBy, TeamRequest, TeamRole, TeamShown,
    TeamSummary, TransferRequest,
};
pub use inbox::{InboxList, InboxNew, InboxRow, SeenMarker};
pub use login::LOGIN_CODE_ALPHABET;
pub use problem::{ApiCode, ProblemDocument, Recovery};
pub use recipients::{EveryoneChoice, RecipientEntry, RecipientForgotten, RecipientList};
pub use search::{
    FieldKind, SearchAnswer, SearchError, SearchField, SearchFields, SearchPart, SearchSpan,
    SearchValue,
};
pub use time::utc;
pub use usage::{UsageReport, UsageWeek};
pub use wire::{
    ActivityItem, ActivityPage, Anchor, Comment, CommentEdit, CommentOrReply, CommentThread,
    DocumentBody, ExchangeRequest, FlareRef, Format, GrantRequest, NamedCursor, NewComment,
    OpenedShare, RenderedDocument, Reply, ResponseList, ResponseRow, Role, ShareDeleted, ShareList,
    ShareRequest, ShareSummary, Shared, TokenIssued, VersionRequest,
};
