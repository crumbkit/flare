//! Every failure of the `flare` command, with its stable code and the next
//! step it names (CLI-3). No message holds a token, a login code, a launch
//! host, a launch URL or a client secret.

use crumbkit::{Call, Failure, Recovery, Then};

mod all;
pub mod search;
pub mod server;
pub mod sharing;
pub mod sign_in;
mod spelled;
mod state;
pub mod teams;

#[cfg(test)]
mod tests;

pub use all::CODES;
pub use server::HeldPort;
pub use sharing::{NextRun, Refused, SharingFailed};
pub use sign_in::SignInAgain;
pub use spelled::{
    CONFIG_IDENTITY_CHANGED, CONFIG_INVALID, CONFIG_TEAMS_CHANGED, CONFIG_UNREADABLE,
    METRICS_UNREADABLE, OIDC_PROVIDER_UNAVAILABLE, OIDC_SECRET_UNAVAILABLE, OPENER_FAILED,
    PAGES_INVALID, PEOPLE_INVALID_PERSON, PROXY_KEYS_UNAVAILABLE, SERVER_PORT_IN_USE, STATE_BUSY,
    STATE_UNUSABLE, STORES_UNAVAILABLE, SYSTEM_UNAVAILABLE, TEAMS_DOCUMENT_REFUSED,
};
pub use state::StateRepair;
pub use teams::TeamsFailed;

/// Why a `flare` command failed.
#[derive(Debug, thiserror::Error, Failure)]
pub enum Failed {
    /// Another program holds the port.
    #[error("port {port} is in use by another program")]
    #[failure(
        code = SERVER_PORT_IN_USE,
        recovery = server::port_in_use(*port, *held, again.clone()),
        field(port = *port)
    )]
    PortInUse {
        /// The port.
        port: u16,
        /// Which port it is.
        held: HeldPort,
        /// The failed `flare serve` with its arguments.
        again: Option<Call>,
    },
    /// The config file could not be read.
    #[error("the config file {path} could not be read: {problem}")]
    #[failure(
        code = CONFIG_UNREADABLE,
        hint = "make the config file readable",
        alternative = Recovery::hint("pass --config with another file"),
        field(path = path)
    )]
    ConfigUnreadable {
        /// The file.
        path: String,
        /// What went wrong.
        problem: String,
    },
    /// The config file is not a flare config.
    #[error("the config file {path} is not a flare config: {problem}")]
    #[failure(
        code = CONFIG_INVALID,
        hint = "fix the config file as the problem says; docs/hosting.md describes each key",
        field(path = path)
    )]
    ConfigInvalid {
        /// The file.
        path: String,
        /// What is wrong.
        problem: String,
    },
    /// The config file has no `hosted` section, which `flare serve` needs.
    #[error(
        "the config file {path} has no hosted section, so flare serve has nothing to serve: flare serve runs only a hosted site"
    )]
    #[failure(
        code = CONFIG_INVALID,
        hint = "fix the config file as the problem says; docs/hosting.md describes each key",
        field(path = path)
    )]
    NoHostedSection {
        /// The file.
        path: String,
    },
    /// The client secret file could not be read or is not safe to read.
    #[error("the client secret file {path} could not be used: {problem}")]
    #[failure(
        code = OIDC_SECRET_UNAVAILABLE,
        hint = "make oidc.client_secret_file name a regular file of 1 to 4096 bytes that the user flare runs as or root owns, with mode 0400 or 0600",
        field(path = path)
    )]
    SecretFileUnavailable {
        /// The file.
        path: String,
        /// Which rule it broke, never its content.
        problem: String,
    },
    /// The provider could not be reached or is misconfigured.
    #[error("the OpenID Connect provider is unavailable: {problem}")]
    #[failure(code = OIDC_PROVIDER_UNAVAILABLE, recovery = Recovery::Retry)]
    ProviderUnavailable {
        /// What went wrong.
        problem: String,
    },
    /// The single sign-on proxy's key set could not be fetched or holds no
    /// usable key, so `flare serve` binds nothing.
    #[error(
        "the single sign-on proxy's key set at proxy.jwks_url ({url}) is unavailable: {problem}"
    )]
    #[failure(
        code = PROXY_KEYS_UNAVAILABLE,
        hint = "check that proxy.jwks_url is the proxy's key set address and that the proxy publishes an RS256 or ES256 key there",
        field(url = url)
    )]
    ProxyKeysUnavailable {
        /// The configured key set address.
        url: String,
        /// What went wrong.
        problem: String,
    },
    /// The page's name, text or slots are not valid.
    #[error("the page is not valid: {problem}")]
    #[failure(code = PAGES_INVALID, hint = "fix the page as the problem says")]
    PageInvalid {
        /// What is wrong.
        problem: String,
    },
    /// The program that opens the browser failed.
    #[error(
        "the program that opens the browser failed: {}{problem}",
        before(.program.as_deref(), " ")
    )]
    #[failure(
        code = OPENER_FAILED,
        recovery = Recovery::Retry,
        field(program = program.as_deref())
    )]
    OpenerFailed {
        /// The opener's path, when flare started one.
        program: Option<String>,
        /// What went wrong.
        problem: String,
    },
    /// Another flare command held the lock of a state file for longer than
    /// this command waits. Nothing is wrong with the file, so the command
    /// runs again once the other one finishes.
    #[error(
        "another flare command is changing {file} {path} and did not finish within {seconds} seconds"
    )]
    #[failure(
        code = STATE_BUSY,
        recovery = Recovery::after("wait for the other flare command to finish", Then::Retry),
        field(path = path)
    )]
    StateBusy {
        /// What the message calls the file, such as "the login labels file".
        file: &'static str,
        /// The file.
        path: String,
        /// How long the command waited.
        seconds: u64,
    },
    /// A file or directory in the state directory cannot be used.
    #[error("{problem}")]
    #[failure(
        code = STATE_UNUSABLE,
        hint = "fix the state file or directory that the problem names",
        alternative = Recovery::hint("remove the state file or directory that the problem names"),
        field(path = path.as_deref())
    )]
    StateUnusable {
        /// The file or directory, when flare holds it.
        path: Option<String>,
        /// The whole message, which names the path where flare prints it.
        problem: String,
    },
    /// A state file holds content flare does not read, or would pass its size.
    #[error("{problem}")]
    #[failure(code = STATE_UNUSABLE, recovery = repair.recovery(path), field(path = path))]
    StateFileRefused {
        /// The file.
        path: String,
        /// The whole message, which names the path.
        problem: String,
        /// The step that repairs the file.
        repair: StateRepair,
    },
    /// The share API's table or bucket is missing or cannot be read.
    #[error("the share API's stores cannot be used: {problem}")]
    #[failure(
        code = STORES_UNAVAILABLE,
        hint = "create the table and the bucket from infra/flare-stores.template.json, and give flare serve credentials that may use them"
    )]
    StoresUnavailable {
        /// What the check found, as flare-aws says it.
        problem: String,
    },
    /// The share API's table or bucket stopped answering, or did not
    /// answer, during a command that a second run finishes.
    #[error("the share API's stores did not answer: {problem}")]
    #[failure(code = STORES_UNAVAILABLE, recovery = Recovery::Retry)]
    StoresStopped {
        /// What did not answer, as the command says it.
        problem: String,
    },
    /// `flare people sign-out` names a person of the other kind than the
    /// one the site names people by. The message does not repeat the
    /// value.
    #[error("the person is not {wanted}: {problem}")]
    #[failure(
        code = PEOPLE_INVALID_PERSON,
        hint = "name the person as hosted.identity names people: by address, or by username under username_claim"
    )]
    InvalidPerson {
        /// What the site names people by, such as "an address".
        wanted: &'static str,
        /// Which rule the value broke.
        problem: String,
    },
    /// The share API's table names people by another kind than
    /// `hosted.identity`, so `flare serve` wrote nothing and binds nothing.
    #[error(
        "the share API's table names people by {recorded}, and hosted.identity names them by {configured}"
    )]
    #[failure(
        code = CONFIG_IDENTITY_CHANGED,
        hint = "set hosted.identity back to the kind the table records",
        alternative = Recovery::hint("point hosted.stores at a new table for the new kind"),
        field(recorded = recorded)
    )]
    IdentityChanged {
        /// The kind the table records, `email` or `username`.
        recorded: String,
        /// The kind `hosted.identity` names.
        configured: String,
    },
    /// The share API's table names people by another kind than
    /// `hosted.identity`, so `flare people sign-out` ended and revoked
    /// nothing. The message does not name the person.
    #[error(
        "the share API's table names people by {recorded}, and hosted.identity names them by {configured}, so flare people sign-out ended no session and revoked no token"
    )]
    #[failure(
        code = CONFIG_IDENTITY_CHANGED,
        hint = "run flare people sign-out with the config that flare serve runs with, whose hosted.identity names people as the table does",
        field(recorded = recorded)
    )]
    SignOutIdentityChanged {
        /// The kind the table records, `email` or `username`.
        recorded: String,
        /// The kind `hosted.identity` names.
        configured: String,
    },
    /// The share API's table stopped answering during `flare people
    /// sign-out`. What it ended before the stop stays ended, and a second
    /// run finishes the work.
    #[error("the share API's stores did not answer: {problem}")]
    #[failure(
        code = STORES_UNAVAILABLE,
        recovery = Recovery::Retry,
        field(sessions_ended = *sessions_ended),
        field(signed_in_during = *signed_in_during),
        field(tokens_revoked = *tokens_revoked)
    )]
    SignOutStopped {
        /// What did not answer and what was ended, as the command says it.
        problem: String,
        /// The sessions it ended before the stop.
        sessions_ended: usize,
        /// Whether it found a session after the wait before the stop.
        signed_in_during: bool,
        /// The tokens it revoked before the stop.
        tokens_revoked: usize,
    },
    /// The teams that `hosted.teams` names stop `flare serve`.
    #[error(transparent)]
    #[failure(forward)]
    Teams(#[from] TeamsFailed),
    /// A log that `flare metrics` was given could not be read.
    #[error("{path} could not be read: {problem}")]
    #[failure(
        code = METRICS_UNREADABLE,
        hint = "pass a readable log file",
        alternative = Recovery::after(
            "pipe the log on standard input",
            Then::Run(Call::new(&["metrics"]))
        ),
        field(path = path)
    )]
    MetricsUnreadable {
        /// The file, or `standard input`.
        path: String,
        /// What went wrong.
        problem: String,
    },
    /// The operating system refused a socket, a thread or random bytes.
    #[error("the operating system refused: {problem}")]
    #[failure(code = SYSTEM_UNAVAILABLE, recovery = Recovery::Retry)]
    System {
        /// What it refused.
        problem: String,
    },
    /// A sharing command failed before or after the server answered.
    #[error(transparent)]
    #[failure(forward)]
    Sharing(#[from] SharingFailed),
    /// The share API refused the request.
    #[error(transparent)]
    #[failure(forward)]
    Refused(#[from] Refused),
    /// A failure of `flare login`'s token exchange.
    #[error(transparent)]
    #[failure(forward)]
    SignIn(SignInAgain),
}

/// `path` followed by `separator`, or nothing without a path, so a message
/// that names a path reads as it did when the path was in its problem.
fn before(path: Option<&str>, separator: &str) -> String {
    path.map(|path| format!("{path}{separator}"))
        .unwrap_or_default()
}
