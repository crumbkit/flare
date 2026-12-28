//! flare's share, grant, file, token, response, team, comment, cursor,
//! seen, past recipient, session and sealing key stores, kept in DynamoDB and S3.
//!
//! [`Stores::connect`] builds a [`DynamoShareStore`], a
//! [`DynamoGrantStore`], an [`S3FileStore`], a [`DynamoTokenStore`], a
//! [`DynamoResponseStore`], a [`DynamoTeamStore`], a [`DynamoCommentStore`],
//! a [`DynamoCursorStore`], a [`DynamoSeenStore`], a [`DynamoRecipientStore`],
//! a [`DynamoSessionStore`], a [`DynamoSealingKeys`] and a
//! [`DynamoShareDeletes`] from a [`HostedConfig`], which names the region,
//! the table and the bucket. Credentials come only
//! from the AWS provider chain. The table and the bucket are those that
//! `infra/flare-stores.template.json` defines, and [`Stores::check`]
//! confirms them before a server listens. [`Stores::identity`] records the
//! identifier kind of the table's first start in one marker item and
//! refuses a later start under the other kind. [`Stores::teams_document`]
//! reads a deployment's teams document from the bucket, under `teams/`.
//!
//! Each store implements its flare-core trait and passes that trait's
//! contract suite. A share, its versions, its grants, login codes, tokens
//! response links, teams, comments, cursors, browser sessions and sealing keys are items of one table with no secondary index, so
//! every read, including every list, is consistent. Each write is one transaction. A write whose answer is lost
//! is sent again with the same token and then settled by a consistent read,
//! so `Unavailable` from a write means its outcome is unknown.
//!
//! No public item names a type of the AWS SDK. The `testing` feature adds
//! `Stores::connect_at`, which points the stores at local stand-ins.
#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "BASE-5: test code"))]

mod config;
mod connect;
mod dynamodb;
mod s3;

pub use config::{BucketName, ConfigError, HostedConfig, Region, TableName};
pub use connect::{CallFailure, CheckError, ErrorCode, Stores};
#[cfg(any(test, feature = "testing"))]
pub use connect::{EndpointUrl, Endpoints, Fault};
pub use dynamodb::{
    DynamoAccessRequests, DynamoCommentStore, DynamoCursorStore, DynamoGrantStore,
    DynamoRecipientStore, DynamoResponseStore, DynamoSealingKeys, DynamoSeenStore,
    DynamoSessionStore, DynamoShareDeletes, DynamoShareStore, DynamoTeamStore, DynamoTokenStore,
    DynamoUsageCounts, IdentityError, TeamsKind, TeamsKindError,
};
pub use s3::{S3FileStore, S3TeamsDocument, TeamsKeyError, TeamsObjectKey};
