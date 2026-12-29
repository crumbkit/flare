//! Types, traits and contract tests that every flare crate shares.
//!
//! Every type with a rule is built only by a parsing constructor that
//! returns a typed error, so the rest of a program never holds an unchecked
//! value. The traits are [`Authenticator`], [`ShareStore`], [`GrantStore`]
//! and [`FileStore`], among others. [`memory`] holds
//! in-memory stores for tests, and [`contract`] holds one suite per trait
//! that each implementation runs from its own tests.
//!
//! A share is a document that one owner publishes in numbered versions and
//! opens to the people a grant names. [`Shares`] decides every request
//! about a share from the caller's [`Person`], their verified address or
//! their username as the deployment's [`IdentityKind`] chooses, the share
//! and its grants, and is the only caller of the share and grant stores.
//! [`Flares`] wraps it with the creators rule and the response links that
//! `--re` writes, and reads the responses to a flare since a cursor.
//! [`TokenStore`] keeps the digests of CLI tokens and login codes.
//! [`Teams`] reads the teams a share can be granted to, [`FlareTeams`]
//! keeps them in a [`TeamStore`], and [`DocumentTeams`] reads them, read
//! only, from a teams document that the deployment writes.

mod access;
mod auth;
mod comment;
pub mod contract;
pub mod deadline;
mod email;
mod error;
mod file;
mod flares;
mod grant;
pub mod lock;
pub mod memory;
pub mod moment;
mod name;
mod page;
mod people;
mod person;
mod ready;
mod recipients;
mod record;
mod response;
mod sealing;
mod seen;
mod session;
mod share;
mod sharing;
mod store;
mod teams;
mod time;
mod token;
mod usage;

/// Implements `TryFrom<&str>` for each named type by calling the type's
/// `FromStr`, which holds the parser, so `Type::try_from(text)` and
/// `text.parse::<Type>()` give the same result.
#[macro_export]
macro_rules! try_from_str {
    ($($name:ty),+ $(,)?) => {$(
        impl ::core::convert::TryFrom<&str> for $name {
            type Error = <$name as ::core::str::FromStr>::Err;

            fn try_from(text: &str) -> ::core::result::Result<Self, Self::Error> {
                text.parse()
            }
        }
    )+};
}

pub use access::{
    ACCESS_REQUEST_LIFE, AccessRequest, Asked, MAX_LISTED_REQUESTS, MAX_NEW_REQUESTS_PER_DAY,
    RequestList,
};
pub use auth::{AuthError, Authenticator, Credential, Principal};
pub use comment::{
    Anchor, Comment, CommentAction, CommentBody, CommentEvent, CommentId, CommentKey, CursorName,
    MAX_COMMENT_CHARS, MAX_COMMENTS_PER_FLARE, MAX_COMMENTS_PER_PERSON, MAX_CONTEXT_CHARS,
    MAX_CURSORS_PER_PERSON, MAX_QUOTE_CHARS, MIN_QUOTE_CHARS, NewComment, Quote, QuoteContext,
};
pub use email::Email;
pub use error::{ParseError, Subject};
pub use file::{
    FileBytes, FileId, ImageKind, ImagePath, MAX_FILE_BYTES, MAX_IMAGE_BYTES, MAX_IMAGE_PATH,
    MAX_IMAGES, MAX_SWEPT_FILES, MAX_UPLOAD_BYTES, MediaType, NewFile, SNIFF_BYTES, SWEEP_AGE,
    StoredFile, SweepReport, VersionImage, VersionImages, sweep_files,
};
pub use flares::{
    ActivityItem, ActivityPage, AllAdmitted, ByIdentity, CommentActivity, CommentDraft,
    CommentThread, CreatorDomain, CreatorList, Creators, CreatorsError, FlareError, Flared, Flares,
    Fresh, Inbox, InboxRow, MAX_COUNTED, MAX_EXAMINED, MAX_FLARES, MAX_READS_AT_ONCE, MAX_SWEPT,
    NamedRecipients, NewFlare, Posted, RecipientError, RecipientName, Recipients, ResponseActivity,
    ResponseTally, ResponsesPage, Revoked, TeamDeletion,
};
pub use flares::{Found, MAX_HITS, SearchError, SearchHit};
pub use grant::{Grant, GrantRevoke, GrantWrite, Grantee, Granter, MAX_GRANTS, Revoker, Role};
pub use name::{FieldName, PageName, PrincipalId, SlotName};
pub use page::{ContentFormat, Fills, Misfit, Page, PageContent, Sample, Slot, Slots};
pub use people::{SIGN_OUT_WAIT, SignOutClock, SignOutError, SignedOut, sign_out};
pub use person::{IdentityKind, Person, PersonId, Username};
pub use ready::Readiness;
pub use recipients::{
    DEFAULT_SUGGESTED, MAX_RECIPIENT_QUERY, MAX_RECIPIENTS, MAX_SUGGESTED, PastRecipient,
    most_recent_first,
};
pub use record::{Blob, MAX_RECORD_BYTES, Record, RecordBody, RecordPath, RecordType};
pub use response::{IndexEntry, MAX_PAGE, NewEntry, NewLink, Position, Reader, ResponseLink};
pub use sealing::{
    KEY_GRACE, KEY_ROTATE_AFTER, KeyBytes, KeyId, SealingKey, SealingKeys, SealingKeysError,
};
pub use seen::{MAX_SEEN_BATCH, SeenMark};
pub use session::{
    MAX_SESSIONS_PER_PERSON, NewSession, SESSION_CAP, SESSION_IDLE, SESSION_REFRESH, SessionRule,
    SessionStore, SessionStoreError,
};
pub use share::{
    DocumentText, HtmlFile, HtmlSize, Listing, MAX_DOCUMENT, MAX_HTML, MAX_LISTED,
    MAX_SHARES_PER_OWNER, MAX_TITLE, MAX_VERSIONS, NewShare, NewVersion, Share, ShareContent,
    ShareId, ShareKind, ShareTitle, ShareVersion, SharedVersion,
};
pub use sharing::{
    Deleted, DeletesSwept, ListedGrant, Opened, OwnedPage, Reach, ShareError, SharedWithMe, Shares,
    Standing, finish_delete, finish_stopped,
};
pub use store::{
    AccessRequests, AccessRequestsError, Added, CommentStore, CommentStoreError, CursorStore,
    DeleteStep, FileCursor, FilePage, FileStore, FileStoreError, GrantStore, GrantStoreError,
    ListKey, ListPage, ListedFile, MAX_FILE_PAGE, MAX_STOPPED, Marked, NoRecipients,
    RecipientStore, RecipientStoreError, ResponseStore, ResponseStoreError, SeenStore,
    SeenStoreError, ShareDeletes, ShareDeletesError, ShareStore, ShareStoreError, Stopped,
    TokenStore, TokenStoreError,
};
#[expect(deprecated, reason = "the old name of TeamId stays for 0.1.x")]
pub use teams::DirectoryTeamId;
pub use teams::{
    Admission, Audience, DOCUMENT_MAX_AGE, DocumentRefused, DocumentTeams, DocumentUnreadable,
    EntryProblem, FlareTeams, Group, JoinedTeam, MAX_DIRECTORY_MEMBERS, MAX_DIRECTORY_TEAMS,
    MAX_DOCUMENT_BYTES, MAX_MEMBERS, MAX_TEAMS_JOINED, MAX_TEAMS_OWNED, MailDomain, ManagedBy,
    NoTeams, RandomBits, Team, TeamId, TeamListing, TeamName, TeamState, TeamStore, TeamStoreError,
    TeamView, Teams, TeamsDocument, TeamsError,
};
pub use time::Timestamp;
pub use token::{
    CODE_LIFE, Digest, LoginCode, NewToken, SpendMark, SpentCode, StoredToken, TOKEN_LIFE, TokenId,
    TokenLabel, UsedCode,
};
pub use usage::{
    Budget, MAX_USAGE_ITEMS, Tally, USAGE_WEEKS, Usage, UsageCounts, UsageError, WeekCount, Weeks,
};
