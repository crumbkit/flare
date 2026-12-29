//! Stores on local stand-ins for DynamoDB and S3, for tests.
//!
//! The clients sign with the fixed made-up keys `flaretest` and
//! `flaretestsecret`, which a stand-in started as the crate's README says
//! accepts, and read nothing from the environment or the AWS config files.
//! An endpoint is never a key of [`HostedConfig`], so a config file cannot
//! send signed requests to another host.

use super::{Stores, timeouts};
use crate::config::{ConfigError, HostedConfig};
use crate::dynamodb::retry::Policy;
use crate::dynamodb::{DynamoClient, Faults};
use crate::s3::S3Client;
use std::time::Duration;

/// The made-up access key id that the stand-ins accept.
const ACCESS_KEY_ID: &str = "flaretest";
/// The made-up secret key that the stand-ins accept.
const SECRET_ACCESS_KEY: &str = "flaretestsecret";

/// The longest endpoint URL, in bytes.
const MAX_ENDPOINT: usize = 2_048;

/// The URL of a stand-in, such as `http://127.0.0.1:8000`: `http://` or
/// `https://` and then 1 or more visible ASCII characters, at most 2,048
/// bytes in all.
///
/// Shortcut: the type checks the scheme and the characters and leaves the
/// rest of the URL to the SDK, because only tests build one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointUrl(String);

impl std::str::FromStr for EndpointUrl {
    type Err = ConfigError;

    fn from_str(text: &str) -> Result<Self, ConfigError> {
        let rest = text
            .strip_prefix("http://")
            .or_else(|| text.strip_prefix("https://"));
        let fits = rest.is_some_and(|rest| {
            !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_graphic())
        }) && text.len() <= MAX_ENDPOINT;
        if fits {
            Ok(Self(text.to_owned()))
        } else {
            Err(ConfigError::Malformed {
                key: "endpoint",
                rule: "an http or https URL of visible ASCII characters",
            })
        }
    }
}
flare_core::try_from_str!(EndpointUrl);

/// The endpoints of the DynamoDB stand-in and the S3 stand-in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    dynamodb: EndpointUrl,
    s3: EndpointUrl,
}

impl Endpoints {
    /// The two stand-ins' endpoints.
    #[must_use]
    pub fn new(dynamodb: EndpointUrl, s3: EndpointUrl) -> Self {
        Self { dynamodb, s3 }
    }
}

/// A fault that every write of the stores meets, so a test can show what a
/// store does when an answer is lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Fault {
    /// Each write is sent and applied, and then its answer is reported as
    /// lost, as a timeout after the send would.
    LoseEveryAnswer,
    /// No write is sent, and each is reported as lost.
    DropEveryRequest,
    /// The first attempt of each file put reaches the stand-in, and the
    /// SDK then reads its answer as a 500, so the SDK sends the put again.
    /// Shares and grants are written as usual.
    FailFirstPutAttempts,
    /// The clients have no credentials, as on a host where the AWS
    /// provider chain finds none, so no call is sent.
    NoCredentials,
    /// A write that names an item another write in flight names is
    /// answered as a transaction conflict, as DynamoDB answers it and
    /// DynamoDB Local does not. Each write holds its items for at least 50
    /// milliseconds.
    ConflictWhileHeld,
}

/// The policy of stores with a fault: a short deadline, so a write whose
/// every answer is lost settles quickly.
const FAULT_POLICY: Policy = Policy {
    deadline: Duration::from_millis(1_500),
    resend_gap: Duration::from_millis(300),
    ..Policy::STORE
};

impl Stores {
    /// The stores for `config` on the stand-ins at `endpoints`.
    #[must_use]
    pub fn connect_at(config: &HostedConfig, endpoints: &Endpoints) -> Self {
        let (dynamodb, s3) = clients(config, endpoints, true);
        Self::from_clients(config, dynamodb, s3, Policy::STORE, Faults::None)
    }

    /// The stores for `config` on the stand-ins at `endpoints`, whose
    /// first resend after an unknown outcome waits `gap`. A test gives a gap
    /// longer than the 20-second deadline, so a write that is sent a second
    /// time before the deadline shows that it did not wait that gap.
    #[must_use]
    pub fn connect_at_with_gap(
        config: &HostedConfig,
        endpoints: &Endpoints,
        gap: Duration,
    ) -> Self {
        let (dynamodb, s3) = clients(config, endpoints, true);
        let policy = Policy {
            resend_gap: gap,
            ..Policy::STORE
        };
        Self::from_clients(config, dynamodb, s3, policy, Faults::None)
    }

    /// The stores for `config` on the stand-ins at `endpoints`, with
    /// `fault`. A lost or dropped write has a deadline of 1.5 seconds; a
    /// failed first put attempt keeps the stores' own policy, so the SDK's
    /// retry ends inside the deadline.
    #[must_use]
    pub fn connect_at_with_fault(
        config: &HostedConfig,
        endpoints: &Endpoints,
        fault: Fault,
    ) -> Self {
        let (faults, policy) = match fault {
            Fault::LoseEveryAnswer => (Faults::LoseAnswers, FAULT_POLICY),
            Fault::DropEveryRequest => (Faults::DropRequests, FAULT_POLICY),
            Fault::FailFirstPutAttempts => (Faults::FailFirstPutAttempts, Policy::STORE),
            Fault::NoCredentials => (Faults::None, Policy::STORE),
            Fault::ConflictWhileHeld => (Faults::ConflictWhileHeld, Policy::STORE),
        };
        let signed = fault != Fault::NoCredentials;
        let (dynamodb, s3) = clients(config, endpoints, signed);
        Self::from_clients(config, dynamodb, s3, policy, faults)
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "connect.rs builds the DynamoDB and S3 clients (SVC-12)"
)]
/// The clients on the stand-ins, which sign with the made-up keys when
/// `signed` is set and have no credentials otherwise.
fn clients(config: &HostedConfig, endpoints: &Endpoints, signed: bool) -> (DynamoClient, S3Client) {
    let region = config.region().as_str().to_owned();
    let mut dynamodb = aws_sdk_dynamodb::Config::builder()
        .behavior_version(aws_sdk_dynamodb::config::BehaviorVersion::latest())
        .timeout_config(timeouts())
        .region(aws_sdk_dynamodb::config::Region::new(region.clone()))
        .endpoint_url(&endpoints.dynamodb.0);
    let mut s3 = aws_sdk_s3::Config::builder()
        .behavior_version(aws_sdk_s3::config::BehaviorVersion::latest())
        .timeout_config(timeouts())
        .region(aws_sdk_s3::config::Region::new(region))
        .endpoint_url(&endpoints.s3.0)
        .force_path_style(true);
    if signed {
        dynamodb = dynamodb.credentials_provider(aws_sdk_dynamodb::config::Credentials::new(
            ACCESS_KEY_ID,
            SECRET_ACCESS_KEY,
            None,
            None,
            "flare-stand-ins",
        ));
        s3 = s3.credentials_provider(aws_sdk_s3::config::Credentials::new(
            ACCESS_KEY_ID,
            SECRET_ACCESS_KEY,
            None,
            None,
            "flare-stand-ins",
        ));
    }
    (
        DynamoClient::from_conf(dynamodb.build()),
        S3Client::from_conf(s3.build()),
    )
}
