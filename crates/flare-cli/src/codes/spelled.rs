//! The spelling of each code of [`Failed`](super::Failed).

use crumbkit::Code;

/// Another program holds the port.
pub const SERVER_PORT_IN_USE: Code<'static> = Code::from_spelling("flare::server::port_in_use");
/// The config file could not be read.
pub const CONFIG_UNREADABLE: Code<'static> = Code::from_spelling("flare::config::unreadable");
/// The config file is not a flare config.
pub const CONFIG_INVALID: Code<'static> = Code::from_spelling("flare::config::invalid");
/// The share API's table records another identifier kind than the config.
pub const CONFIG_IDENTITY_CHANGED: Code<'static> =
    Code::from_spelling("flare::config::identity_changed");
/// The share API's table holds team grants made under other teams than
/// the config names.
pub const CONFIG_TEAMS_CHANGED: Code<'static> = Code::from_spelling("flare::config::teams_changed");
/// The client secret could not be read from its file.
pub const OIDC_SECRET_UNAVAILABLE: Code<'static> =
    Code::from_spelling("flare::oidc::secret_unavailable");
/// The OpenID Connect provider could not be reached or is misconfigured.
pub const OIDC_PROVIDER_UNAVAILABLE: Code<'static> =
    Code::from_spelling("flare::oidc::provider_unavailable");
/// The single sign-on proxy's key set could not be fetched or holds no
/// usable key.
pub const PROXY_KEYS_UNAVAILABLE: Code<'static> =
    Code::from_spelling("flare::proxy::keys_unavailable");
/// The page's name, text or slots are not valid.
pub const PAGES_INVALID: Code<'static> = Code::from_spelling("flare::pages::invalid");
/// The program that opens the browser failed.
pub const OPENER_FAILED: Code<'static> = Code::from_spelling("flare::opener::failed");
/// Another flare command held the lock of a state file for longer than a
/// command waits for it.
pub const STATE_BUSY: Code<'static> = Code::from_spelling("flare::state::busy");
/// A file or directory in flare's state directory cannot be used.
pub const STATE_UNUSABLE: Code<'static> = Code::from_spelling("flare::state::unusable");
/// The person that `flare people sign-out` names is not of the kind the
/// site names people by.
pub const PEOPLE_INVALID_PERSON: Code<'static> =
    Code::from_spelling("flare::people::invalid_person");
/// The share API's table or bucket is missing or cannot be read.
pub const STORES_UNAVAILABLE: Code<'static> = Code::from_spelling("flare::stores::unavailable");
/// The teams document that `hosted.teams` names could not be read or was
/// refused when `flare serve` started.
pub const TEAMS_DOCUMENT_REFUSED: Code<'static> =
    Code::from_spelling("flare::teams::document_refused");
/// A log that `flare metrics` was given could not be read.
pub const METRICS_UNREADABLE: Code<'static> = Code::from_spelling("flare::metrics::unreadable");
/// The operating system refused a socket, a thread or random bytes.
pub const SYSTEM_UNAVAILABLE: Code<'static> = Code::from_spelling("flare::system::unavailable");
