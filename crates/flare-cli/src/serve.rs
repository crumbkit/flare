//! `flare serve`: serves the hosted site that the config's `hosted`
//! section describes, behind a TLS proxy, until Ctrl-C or SIGTERM. A config
//! without a `hosted` section is refused before anything binds.
//!
//! The hosted site reads no board, runs no board program, writes no server
//! file and has no idle exit. It signs people in through flare's OpenID
//! Connect sign-in, whose client secret it reads from the configured file,
//! or through the signed token of a single sign-on proxy, whose key set it
//! fetches before it binds. After the sign-in connects, it checks the
//! DynamoDB table and the S3 bucket that the hosted section's stores name
//! before it binds and serves the share API from them, with the images of
//! shares kept in the bucket, and reads the teams document that
//! `hosted.teams` names, when it names one.

mod hosted;
mod teams;

use crate::cli::ServeArgs;
use crate::codes::{Failed, HeldPort};
use crate::config;
use crate::documents::Served;
use crate::env::Snapshot;
use crumbkit::Call;
use flare_auth_oidc::{
    ClientSecretSource, ConnectError, FileSecret, OidcAuthenticator, OidcConfig,
};
use flare_aws::{DynamoSealingKeys, DynamoSessionStore};
use flare_core::{PageStore, RecordStore};
use flare_server::{App, BindError, HostedSignIn, Listeners, Metrics, Schemas};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tokio::signal::unix::{SignalKind, signal};

/// Why the server stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stop {
    /// SIGTERM.
    Shutdown,
    /// Ctrl-C, which exits 130 (CLI-8).
    Interrupted,
}

fn system(error: impl std::fmt::Display) -> Failed {
    Failed::System {
        problem: error.to_string(),
    }
}

/// The stores that keep browser sessions and sealing keys in the hosted
/// site's table, so every process of the site shares them.
struct Persisted {
    sessions: DynamoSessionStore,
    keys: DynamoSealingKeys,
}

/// Connects the OpenID Connect authenticator, reading the client secret
/// from the file `path`.
async fn connect(
    config: OidcConfig,
    path: &Path,
    stored: Option<Persisted>,
) -> Result<OidcAuthenticator, Failed> {
    let shown = path.display().to_string();
    connect_with(
        config,
        &FileSecret::new(path),
        |problem| Failed::SecretFileUnavailable {
            path: shown.clone(),
            problem,
        },
        stored,
    )
    .await
}

async fn connect_with(
    config: OidcConfig,
    source: &impl ClientSecretSource,
    unreadable: impl Fn(String) -> Failed,
    stored: Option<Persisted>,
) -> Result<OidcAuthenticator, Failed> {
    let connected = match stored {
        Some(Persisted { sessions, keys }) => {
            OidcAuthenticator::connect_stored(config, source, sessions, keys).await
        }
        None => OidcAuthenticator::connect(config, source).await,
    };
    connected.map_err(|error| match error {
        ConnectError::Secret(error) => unreadable(error.to_string()),
        other => Failed::ProviderUnavailable {
            problem: other.to_string(),
        },
    })
}

/// Waits for SIGTERM or Ctrl-C.
struct Signals {
    terminate: tokio::signal::unix::Signal,
    interrupt: tokio::signal::unix::Signal,
}

impl Signals {
    fn install() -> Result<Self, Failed> {
        Ok(Self {
            terminate: signal(SignalKind::terminate()).map_err(system)?,
            interrupt: signal(SignalKind::interrupt()).map_err(system)?,
        })
    }

    // Both `recv` futures are cancel-safe, so the one that loses the select
    // drops no signal that a later call needs.
    async fn wait(&mut self) -> Stop {
        tokio::select! {
            _ = self.terminate.recv() => Stop::Shutdown,
            _ = self.interrupt.recv() => Stop::Interrupted,
        }
    }
}

/// The refusal of a config that has no `hosted` section. A missing default
/// file is refused as unreadable, as a missing `--config` file is.
fn no_site(path: Option<PathBuf>) -> Failed {
    let Some(path) = path else {
        return Failed::ConfigUnreadable {
            path: "$XDG_CONFIG_HOME/flare/config.json".to_owned(),
            problem: "neither XDG_CONFIG_HOME nor HOME is an absolute path".to_owned(),
        };
    };
    let shown = path.display().to_string();
    match std::fs::metadata(&path) {
        Ok(_) => Failed::NoHostedSection { path: shown },
        Err(error) => Failed::ConfigUnreadable {
            path: shown,
            problem: error.to_string(),
        },
    }
}

/// Runs `flare serve` and returns why it stopped.
///
/// # Errors
///
/// Returns the failure that stopped it before or while it served. Before
/// anything binds, it returns [`Failed::ConfigUnreadable`] when no config
/// file exists, and [`Failed::NoHostedSection`] for a config without a
/// `hosted` section.
pub(crate) async fn run(args: &ServeArgs, env: &Snapshot) -> Result<(Served, Stop), Failed> {
    // A config failure names no held port.
    let config = config::load(args.config.as_deref(), env)?;
    let Some(site) = config.site else {
        return Err(no_site(config::path(args.config.as_deref(), env)));
    };
    let metrics = Metrics::new(config.metrics);
    hosted::hosted(site, metrics)
        .await
        .map_err(|error| error.serving_again(again(args)))
}

/// `flare serve` with the arguments of `args`, which a held port's
/// recovery runs again once the port is free.
fn again(args: &ServeArgs) -> Call {
    let call = Call::new(&["serve"]);
    match args.config.as_deref() {
        Some(config) => call.value("config", config.display().to_string()),
        None => call,
    }
}

/// The failure of a bind, where `held` says which port a held `port` is.
fn bind_failed(error: BindError, held: impl Fn(u16) -> HeldPort) -> Failed {
    match error {
        BindError::PortInUse { port } => Failed::PortInUse {
            port,
            held: held(port),
            again: None,
        },
        other => system(other),
    }
}

/// Serves `app` until a signal.
async fn serve<P, R, S, H>(
    listeners: Listeners,
    app: App<P, R, S, flare_auth_oidc::SystemClock, H>,
    signals: &mut Signals,
) -> Result<(Served, Stop), Failed>
where
    P: PageStore + 'static,
    R: RecordStore + 'static,
    S: Schemas + 'static,
    H: HostedSignIn,
{
    let caught = OnceLock::new();
    let shutdown = async {
        let _ = caught.set(signals.wait().await);
    };
    // A hosted site writes no server file and has no idle exit, so it
    // stops only after a signal.
    listeners.serve(app, shutdown).await.map_err(system)?;
    let stop = caught.get().copied().unwrap_or(Stop::Shutdown);
    let served = Served {
        stopped: match stop {
            Stop::Shutdown => "shutdown",
            Stop::Interrupted => "interrupted",
        },
    };
    Ok((served, stop))
}
