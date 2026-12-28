//! [`Stores`]: the five stores on one table and one bucket, built from a
//! [`HostedConfig`] and the AWS provider chain, and the check that a server
//! makes before it listens.

use crate::config::HostedConfig;
use crate::dynamodb::retry::{Policy, bounded};
use crate::dynamodb::{
    DynamoAccessRequests, DynamoClient, DynamoCommentStore, DynamoCursorStore, DynamoGrantStore,
    DynamoRecipientStore, DynamoResponseStore, DynamoSealingKeys, DynamoSeenStore,
    DynamoSessionStore, DynamoShareDeletes, DynamoShareStore, DynamoTeamStore, DynamoTokenStore,
    DynamoUsageCounts, Faults, Table,
};
use crate::dynamodb::{IdentityError, TeamsKind, TeamsKindError};
use crate::s3::{Bucket, S3Client, S3FileStore, S3TeamsDocument, TeamsObjectKey};
use aws_config::timeout::TimeoutConfig;
use aws_sdk_dynamodb::config::http::HttpResponse;
use aws_sdk_dynamodb::error::{ProvideErrorMetadata, SdkError};
use aws_sdk_dynamodb::types::{KeyType, ScalarAttributeType};
use flare_core::Readiness;
use std::time::Duration;

/// How long one attempt of one call may take before the SDK gives up on it.
const ATTEMPT_TIMEOUT: Duration = Duration::from_secs(6);

/// The timeouts of every call: [`ATTEMPT_TIMEOUT`] for one attempt, and the
/// deadline of a store call for all attempts of it.
fn timeouts() -> TimeoutConfig {
    TimeoutConfig::builder()
        .operation_attempt_timeout(ATTEMPT_TIMEOUT)
        .operation_timeout(Policy::STORE.deadline)
        .build()
}

/// The stores of a hosted flare.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Stores {
    /// Shares and their versions, in the table.
    pub shares: DynamoShareStore,
    /// The grants of shares, in the table.
    pub grants: DynamoGrantStore,
    /// The files of shares, in the bucket.
    pub files: S3FileStore,
    /// Login codes and CLI tokens, in the table.
    pub tokens: DynamoTokenStore,
    /// The links from responses to flares, in the table.
    pub responses: DynamoResponseStore,
    /// Teams and their members, in the table.
    pub teams: DynamoTeamStore,
    /// Comments and replies, in the table, which share the responses'
    /// position counter.
    pub comments: DynamoCommentStore,
    /// Named activity cursors, in the table.
    pub cursors: DynamoCursorStore,
    /// Each reader's seen markers, in the table.
    pub seen: DynamoSeenStore,
    /// Each granter's past recipients, in the table.
    pub recipients: DynamoRecipientStore,
    /// Access requests, in the table.
    pub access: DynamoAccessRequests,
    /// Browser sessions, in the table.
    pub sessions: DynamoSessionStore,
    /// The keys that seal the sign-in state, in the table.
    pub keys: DynamoSealingKeys,
    /// The usage page's counts, from one scan of the table.
    pub usage: DynamoUsageCounts,
    /// The deletes of shares and everything stored under them, in the table.
    pub deletes: DynamoShareDeletes,
    table: Table,
    bucket: Bucket,
}

/// What [`Stores::check`] found wrong. Each names the part to fix.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum CheckError {
    /// The table does not exist.
    #[error("the DynamoDB table does not exist; create it from infra/flare-stores.template.json")]
    TableMissing,
    /// The table's keys are not the string keys `pk` and `sk`.
    #[error(
        "the DynamoDB table has another key schema; flare needs the string hash key pk and the \
         string range key sk that infra/flare-stores.template.json defines"
    )]
    TableKeySchema,
    /// The bucket does not exist.
    #[error("the S3 bucket does not exist; create it from infra/flare-stores.template.json")]
    BucketMissing,
    /// The table could not be read, such as for a refused request or a
    /// network failure.
    #[error("the DynamoDB table could not be read: {0}")]
    TableUnavailable(CallFailure),
    /// The bucket could not be read, such as for a refused request or a
    /// network failure.
    #[error("the S3 bucket could not be read: {0}")]
    BucketUnavailable(CallFailure),
}

/// How one call of [`Stores::check`] failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum CallFailure {
    /// AWS answered with this error code, such as `AccessDeniedException`.
    #[error("AWS answered with the error code {0}")]
    Code(ErrorCode),
    /// AWS answered with this HTTP status and no error code that flare
    /// prints. S3 sends no error code in the answer to a `HEAD` request.
    #[error("AWS answered with the HTTP status {0}")]
    Status(u16),
    /// The SDK reported a dispatch failure that is neither a network
    /// failure nor a timeout, and no answer came back. The usual cause is
    /// AWS credentials that the SDK could not find or that have expired,
    /// because the SDK resolves them before it sends the call. An
    /// interceptor or endpoint failure, or rarely an answer cut off
    /// partway, gives it too.
    #[error(
        "no answer came back from the call; the usual cause is AWS credentials that flare could not find or that have expired, so check the credentials that the host gives flare"
    )]
    DispatchFailed,
    /// No answer came, such as for a network failure, a wrong region or a
    /// call that ran past its deadline.
    #[error("no answer came; check the network and the region")]
    NoAnswer,
}

/// An error code that AWS answered with: 1 to 128 ASCII letters, digits,
/// dots, colons, hyphens, underscores and `#` signs. Only flare-aws builds
/// one, so a message never prints other text from an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorCode(String);

/// The longest error code that [`ErrorCode`] holds, in bytes.
const MAX_CODE: usize = 128;

impl ErrorCode {
    /// The code, when `text` is plain enough to print.
    fn plain(text: &str) -> Option<Self> {
        let plain = !text.is_empty()
            && text.len() <= MAX_CODE
            && text.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b':' | b'-' | b'_' | b'#')
            });
        plain.then(|| Self(text.to_owned()))
    }

    /// The code, such as `AccessDeniedException`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for ErrorCode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl CallFailure {
    /// How the call that gave `error` failed. A dispatch failure that is
    /// neither a network failure nor a timeout gives
    /// [`CallFailure::DispatchFailed`]. The SDK resolves the credentials and
    /// signs the request before it sends it, and reports a failure there as
    /// such a dispatch failure. Any other error with no error code that
    /// flare prints and no answer gives [`CallFailure::NoAnswer`].
    fn of<E: ProvideErrorMetadata>(error: &SdkError<E, HttpResponse>) -> Self {
        if let SdkError::DispatchFailure(failure) = error
            && !failure.is_io()
            && !failure.is_timeout()
        {
            return Self::DispatchFailed;
        }
        match (
            error.code().and_then(ErrorCode::plain),
            error.raw_response(),
        ) {
            (Some(code), _) => Self::Code(code),
            (None, Some(raw)) => Self::Status(raw.status().as_u16()),
            (None, None) => Self::NoAnswer,
        }
    }
}

impl Stores {
    /// The stores for `config`, with credentials from the AWS provider
    /// chain: the environment, a web identity token, or a container or
    /// instance role.
    #[expect(
        clippy::disallowed_methods,
        reason = "connect.rs builds the DynamoDB and S3 clients (SVC-12)"
    )]
    pub async fn connect(config: &HostedConfig) -> Self {
        let shared = aws_config::defaults(aws_config::BehaviorVersion::latest())
            .region(aws_config::Region::new(config.region().as_str().to_owned()))
            .timeout_config(timeouts())
            .load()
            .await;
        Self::from_clients(
            config,
            DynamoClient::new(&shared),
            S3Client::new(&shared),
            Policy::STORE,
            Faults::None,
        )
    }

    fn from_clients(
        config: &HostedConfig,
        dynamodb: DynamoClient,
        s3: S3Client,
        policy: Policy,
        faults: Faults,
    ) -> Self {
        let table = Table::new(dynamodb, config.table().clone(), policy, faults);
        let bucket = Bucket::new(s3, config.bucket().clone(), policy, faults);
        Self {
            shares: DynamoShareStore::from_table(table.clone()),
            grants: DynamoGrantStore::from_table(table.clone()),
            files: S3FileStore::from_bucket(bucket.clone()),
            tokens: DynamoTokenStore::from_table(table.clone()),
            teams: DynamoTeamStore::from_table(table.clone()),
            responses: DynamoResponseStore::from_table(table.clone()),
            comments: DynamoCommentStore::from_table(table.clone()),
            cursors: DynamoCursorStore::from_table(table.clone()),
            seen: DynamoSeenStore::from_table(table.clone()),
            usage: DynamoUsageCounts::from_table(table.clone()),
            recipients: DynamoRecipientStore::from_table(table.clone()),
            access: DynamoAccessRequests::from_table(table.clone()),
            sessions: DynamoSessionStore::from_table(table.clone()),
            keys: DynamoSealingKeys::from_table(table.clone()),
            deletes: DynamoShareDeletes::from_table(table.clone()),
            table,
            bucket,
        }
    }

    /// The teams document at `key` in the bucket, which the deployment's
    /// sync job writes and flare only reads.
    #[must_use]
    pub fn teams_document(&self, key: TeamsObjectKey) -> S3TeamsDocument {
        S3TeamsDocument::new(self.bucket.clone(), key)
    }

    /// Records `kind` in the table's identity marker when the table has
    /// none, and checks that the marker records `kind`, so a server can
    /// refuse to start under a kind other than the one its grants, teams
    /// and tokens were written under. A table that holds items and no
    /// marker was written before the marker and is recorded as the email
    /// kind.
    ///
    /// # Errors
    ///
    /// Returns [`IdentityError::Changed`], with nothing written, when the
    /// marker records the other kind, and [`IdentityError::Unavailable`]
    /// when the table cannot be read or written.
    pub async fn identity(&self, kind: flare_core::IdentityKind) -> Result<(), IdentityError> {
        crate::dynamodb::identity::settle(&self.table, kind).await
    }

    /// The kind the table names people by, read without writing the
    /// marker, so a command that acts on one person, such as a sign-out,
    /// can refuse a config of the other kind. A table that holds items and
    /// no marker answers the email kind, as [`Stores::identity`] records
    /// it, and a table that holds nothing answers `None`.
    ///
    /// # Errors
    ///
    /// Returns [`IdentityError::Unavailable`] when the table cannot be
    /// read.
    pub async fn recorded_identity(
        &self,
    ) -> Result<Option<flare_core::IdentityKind>, IdentityError> {
        crate::dynamodb::identity::recorded(&self.table).await
    }

    /// Records `kind` in the table's teams marker unless the table holds a
    /// team grant made under other teams, and checks that the marker then
    /// records `kind`, so a server can refuse to start under teams that
    /// would open a team grant to another group of people. A table with
    /// team grants and no marker is recorded as stored teams. Call it after
    /// [`Stores::identity`].
    ///
    /// The check scans the whole table for team grants when the marker does
    /// not already record `kind`, and the scan may take up to `scan_time`.
    ///
    /// # Errors
    ///
    /// Returns [`TeamsKindError::Changed`], naming the first team grant it
    /// found and with nothing written, when the marker records other teams
    /// and a team grant remains, [`TeamsKindError::ScanTooSlow`] when the
    /// scan runs past `scan_time`, and [`TeamsKindError::Unavailable`] when
    /// the table cannot be read or written.
    pub async fn teams_kind(
        &self,
        kind: TeamsKind,
        scan_time: Duration,
    ) -> Result<(), TeamsKindError> {
        crate::dynamodb::teams_kind::settle(&self.table, kind, scan_time).await
    }

    /// Checks that the table exists with the string keys `pk` and `sk`, and
    /// that the bucket exists, so a server can refuse to start.
    ///
    /// # Errors
    ///
    /// Returns the [`CheckError`] that names the missing or mismatched part.
    pub async fn check(&self) -> Result<(), CheckError> {
        let describe = self
            .table
            .client()
            .describe_table()
            .table_name(self.table.name());
        let described = bounded(describe.send()).await;
        let table = match described {
            Ok(output) => output.table.ok_or(CheckError::TableMissing)?,
            Err(error)
                if error
                    .as_service_error()
                    .is_some_and(|error| error.is_resource_not_found_exception()) =>
            {
                return Err(CheckError::TableMissing);
            }
            Err(error) => return Err(CheckError::TableUnavailable(CallFailure::of(&error))),
        };
        let keys: Vec<(&str, &KeyType)> = table
            .key_schema()
            .iter()
            .map(|key| (key.attribute_name(), key.key_type()))
            .collect();
        let strings = ["pk", "sk"].iter().all(|name| {
            table.attribute_definitions().iter().any(|definition| {
                definition.attribute_name() == *name
                    && *definition.attribute_type() == ScalarAttributeType::S
            })
        });
        if keys != [("pk", &KeyType::Hash), ("sk", &KeyType::Range)] || !strings {
            return Err(CheckError::TableKeySchema);
        }
        let head = self
            .bucket
            .client()
            .head_bucket()
            .bucket(self.bucket.name());
        let headed = bounded(head.send()).await;
        match headed {
            Ok(_) => Ok(()),
            Err(error)
                if error
                    .raw_response()
                    .is_some_and(|raw| raw.status().as_u16() == 404) =>
            {
                Err(CheckError::BucketMissing)
            }
            Err(error) => Err(CheckError::BucketUnavailable(CallFailure::of(&error))),
        }
    }
}

/// The readiness of a running server: the table and the bucket answer the
/// calls of [`Stores::check`], each bounded by what remains of the
/// request's deadline. A failure logs one warning that names the part.
impl Readiness for Stores {
    async fn ready(&self) -> bool {
        match self.check().await {
            Ok(()) => true,
            Err(error) => {
                tracing::warn!(%error, "a readiness check found a store that does not answer");
                false
            }
        }
    }
}

#[cfg(any(test, feature = "testing"))]
pub use stand_ins::{EndpointUrl, Endpoints, Fault};

/// The stores on local stand-ins, for tests.
#[cfg(any(test, feature = "testing"))]
mod stand_ins;
