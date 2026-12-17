//! The hosted site of `flare serve`: it builds the share API's store
//! clients, which sends no request, connects the sign-in, which reads the
//! client secret and reaches the provider or the proxy's key set, then
//! checks the stores, the identifier kind and the teams their table
//! records, reads the teams document that `hosted.teams` names, and only
//! then binds the listen address. It reads no board and runs no child
//! process; its page and record stores are empty and in memory, so
//! `/flare/` and `/pages/<name>` answer 404.

use super::teams::{HostedTeams, hosted_teams, teams_kind};
use super::{Persisted, Signals, Stop, bind_failed, connect, serve};
use crate::cli::ServeArgs;
use crate::codes::{Failed, HeldPort, TeamsFailed};
use crate::config::{
    Hosted, HostedCreators, NoAccess, Secret, Sharing as SharingConfig, SignIn, TeamsSource,
};
use crate::documents::Served;
use crate::log;
use flare_auth_oidc::{Admit, OidcAuthenticator, ProxyAuthenticator, ProxyConfig};
use flare_aws::{
    DynamoAccessRequests, DynamoCommentStore, DynamoCursorStore, DynamoGrantStore,
    DynamoRecipientStore, DynamoResponseStore, DynamoSealingKeys, DynamoSeenStore,
    DynamoShareStore, DynamoTokenStore, IdentityError, S3FileStore, Stores, TeamsKindError,
};
use flare_core::memory::{MemoryPageStore, MemoryRecordStore};
use flare_core::{Flares, IdentityKind, NamedRecipients};
use flare_server::{
    App, Brand, ContentHost, HostedSignIn, Limits, Listeners, Metrics, NoAccessRequests, NoSchemas,
    PublicOrigin, Sharing, Site, UsagePage,
};
use std::net::SocketAddr;

/// Serves the hosted site: connects its sign-in and checks its stores
/// before it binds. `args` says only whether `--board` or
/// `--board-program` was given, which the site ignores with a warning.
pub(super) async fn hosted(
    hosted: Hosted,
    metrics: Metrics,
    args: &ServeArgs,
) -> Result<(Served, Stop), Failed> {
    let Hosted {
        origin,
        listen,
        sign_in,
        sharing,
        usage,
        brand,
    } = hosted;
    let admit = sign_in.admit().clone();
    let kind = sign_in.identity().kind();
    // Building the clients sends no request, and the sign-in does not touch
    // the session and key stores while it connects, so a bad secret, an
    // unreachable provider or an unreachable key set fails before any
    // request reaches the table or the bucket.
    let stores = Stores::connect(&sharing.stores).await;
    let sign_in = match sign_in {
        SignIn::Oidc {
            config,
            secret_file,
        } => {
            let persisted = Persisted {
                sessions: stores.sessions.clone(),
                keys: stores.keys.clone(),
            };
            Connected::Oidc(connect(config, &Secret::File(secret_file), Some(persisted)).await?)
        }
        SignIn::Proxy(config) => Connected::Proxy(connect_proxy(config).await?),
    };
    let stores = checked(stores, kind, &sharing.teams).await?;
    let teams = hosted_teams(&sharing.teams, &stores, kind).await?;
    if sharing.open_to_anyone {
        tracing::warn!(
            "hosted.creators is \"anyone admitted\" under an anyone admit rule, so any account the issuer verifies can sign in and share"
        );
    }
    let usage = usage.map(|readers| {
        let page = UsagePage::new(stores.usage.clone(), *readers);
        // A teams document's teams are not in the table.
        match sharing.teams {
            TeamsSource::Stored => page,
            TeamsSource::File(_) | TeamsSource::Object(_) => page.without_teams(),
        }
    });
    let content = sharing
        .content_origin
        .clone()
        .map(|origin| ContentHost::new(origin, stores.keys.clone()));
    // The `/cli/login` confirmation page seals its token under the same
    // keys, so any instance of the site can answer its post.
    let sealing = stores.keys.clone();
    let sharing = share_api(*sharing, stores, teams, admit, kind);
    let board_flags = args.board.board.is_some() || args.board.board_program.is_some();
    let start = Start {
        board_flags,
        origin,
        listen,
        metrics,
        sharing,
        content,
        sealing,
        usage,
        brand,
    };
    match sign_in {
        Connected::Oidc(oidc) => start.serve(oidc).await,
        Connected::Proxy(proxy) => start.serve(proxy).await,
    }
}

/// The stores, once their table and bucket answer and the table records
/// `kind` and the teams of `teams`, which a first start writes. A table
/// that records another kind is refused, with nothing written, and so is
/// one that holds a team grant made under other teams.
async fn checked(
    stores: Stores,
    kind: IdentityKind,
    teams: &TeamsSource,
) -> Result<Stores, Failed> {
    let unavailable = |problem: String| Failed::StoresUnavailable { problem };
    stores
        .check()
        .await
        .map_err(|error| unavailable(error.to_string()))?;
    match stores.identity(kind).await {
        Ok(()) => {}
        Err(IdentityError::Changed { recorded }) => {
            return Err(Failed::IdentityChanged {
                recorded: recorded.as_str().to_owned(),
                configured: kind.as_str().to_owned(),
            });
        }
        Err(error) => return Err(unavailable(error.to_string())),
    }
    let configured = teams_kind(teams);
    match stores.teams_kind(configured).await {
        Ok(()) => Ok(stores),
        Err(TeamsKindError::Changed {
            recorded,
            share,
            team,
        }) => Err(Failed::Teams(TeamsFailed::Changed {
            recorded: recorded.as_str().to_owned(),
            configured: configured.as_str().to_owned(),
            share: share.as_str().to_owned(),
            team: team.as_str().to_owned(),
        })),
        Err(error) => Err(unavailable(error.to_string())),
    }
}

/// A hosted site's connected sign-in.
#[expect(
    clippy::large_enum_variant,
    reason = "one value lives on the stack while the hosted site starts, and boxing it saves nothing"
)]
enum Connected {
    Oidc(OidcAuthenticator),
    Proxy(ProxyAuthenticator),
}

/// Fetches the proxy's key set, naming `proxy.jwks_url` when it cannot.
async fn connect_proxy(config: ProxyConfig) -> Result<ProxyAuthenticator, Failed> {
    let url = config.jwks_url().as_str().to_owned();
    ProxyAuthenticator::connect(config)
        .await
        .map_err(|error| Failed::ProxyKeysUnavailable {
            url,
            problem: error.to_string(),
        })
}

/// What the hosted site serves with, once its sign-in is connected.
struct Start {
    /// Whether `--board` or `--board-program` was given.
    board_flags: bool,
    origin: PublicOrigin,
    listen: SocketAddr,
    metrics: Metrics,
    sharing: HostedApi,
    content: Option<ContentHost>,
    sealing: DynamoSealingKeys,
    usage: Option<UsagePage>,
    brand: Box<Brand>,
}

impl Start {
    /// Binds the listen address and serves the hosted site with `sign_in`.
    async fn serve<H: HostedSignIn>(self, sign_in: H) -> Result<(Served, Stop), Failed> {
        let mut signals = Signals::install()?;
        log::start();
        if self.board_flags {
            tracing::warn!(
                "a hosted site does not use a board, so flare serve ignores --board and --board-program"
            );
        }
        let listeners = Listeners::bind_hosted(self.listen)
            .map_err(|error| bind_failed(error, |_| HeldPort::Hosted))?;
        tracing::info!(
            origin = self.origin.as_str(),
            "flare serves the hosted site, which needs a TLS proxy in front of it"
        );
        let site = Site::Hosted {
            origin: self.origin,
            sign_in,
        };
        let app: App<_, _, _, _, H> = App::new(
            MemoryPageStore::new(),
            MemoryRecordStore::new(),
            NoSchemas,
            site,
            Limits::default(),
        )
        .with_metrics(self.metrics)
        .with_brand(*self.brand);
        let app = match self.sharing {
            HostedApi::NotFound(sharing) => app.with_sharing(sharing),
            HostedApi::AskOwner(sharing) => app.with_sharing(sharing),
        };
        let app = match self.content {
            Some(content) => app.with_content_host(content),
            None => app,
        };
        let app = app.with_sealing_keys(self.sealing);
        let app = match self.usage {
            Some(usage) => app.with_usage(usage),
            None => app,
        };
        serve(None, listeners, app, &mut signals).await
    }
}

/// The share API on the hosted site's table and bucket, keeping access
/// requests in `A`.
type HostedSharing<A = NoAccessRequests> = Sharing<
    DynamoShareStore,
    DynamoGrantStore,
    DynamoResponseStore,
    DynamoCommentStore,
    DynamoCursorStore,
    DynamoTokenStore,
    NamedRecipients,
    HostedTeams,
    HostedCreators,
    S3FileStore,
    DynamoSeenStore,
    DynamoRecipientStore,
    A,
>;

/// The share API as `hosted.no_access` sets it up.
enum HostedApi {
    /// A person without access gets the not-found page.
    NotFound(HostedSharing),
    /// A person without access can ask the owner, and the requests live in
    /// the table.
    AskOwner(HostedSharing<DynamoAccessRequests>),
}

/// The share API on the checked table and bucket, naming people of
/// `kind`, reading its teams from `teams`, keeping images in the bucket and
/// each reader's seen markers, each granter's past recipients and, when
/// `hosted.no_access` is `"ask_owner"`, access requests in the table, and
/// accepting a token only while `admit` admits its owner.
fn share_api(
    config: SharingConfig,
    stores: Stores,
    teams: HostedTeams,
    admit: Admit,
    kind: IdentityKind,
) -> HostedApi {
    let flares = Flares::new(
        stores.shares,
        stores.grants,
        stores.responses,
        stores.comments,
        stores.cursors,
        config.creators,
    )
    .with_teams(teams)
    .with_identity(kind)
    .with_recipients(stores.recipients);
    let api = Sharing::new(flares, stores.tokens, config.recipients, admit)
        .with_everyone_signed_in(config.everyone_signed_in)
        .with_files(stores.files)
        .with_seen(stores.seen);
    let api = match config.get_flare {
        Some(address) => api.with_get_flare(address),
        None => api,
    };
    match config.no_access {
        NoAccess::NotFound => HostedApi::NotFound(api),
        NoAccess::AskOwner => HostedApi::AskOwner(api.with_access_requests(stores.access)),
    }
}
