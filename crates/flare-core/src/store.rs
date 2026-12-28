//! The [`RecordStore`] and [`PageStore`] traits and their errors, and the
//! [`ShareStore`], [`GrantStore`], [`FileStore`], [`TokenStore`],
//! [`ResponseStore`], [`SeenStore`], [`RecipientStore`], [`AccessRequests`]
//! and [`ShareDeletes`] traits in submodules.
//!
//! Every trait is async, written as methods that return
//! `impl Future<Output = …> + Send`, so this crate needs no runtime and no
//! `async-trait`. No signature names an HTTP, SDK or Board type.

mod access;
mod comments;
mod deletes;
mod files;
mod grants;
mod list_key;
mod recipients;
mod responses;
mod seen;
mod shares;
mod tokens;

pub use access::{AccessRequests, AccessRequestsError};
pub use comments::{Added, CommentStore, CommentStoreError, CursorStore};
pub use deletes::{DeleteStep, MAX_STOPPED, Marked, ShareDeletes, ShareDeletesError, Stopped};
pub use files::{FileCursor, FilePage, FileStore, FileStoreError, ListedFile, MAX_FILE_PAGE};
pub use grants::{GrantStore, GrantStoreError};
pub use list_key::{ListKey, ListPage};
pub use recipients::{NoRecipients, RecipientStore, RecipientStoreError};
pub use responses::{ResponseStore, ResponseStoreError};
pub use seen::{SeenStore, SeenStoreError};
pub use shares::{ShareStore, ShareStoreError};
pub use tokens::{TokenStore, TokenStoreError};
