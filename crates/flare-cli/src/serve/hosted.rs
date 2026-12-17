//! The hosted site of `flare serve`: it checks the share API's stores, the
//! identifier kind and the teams their table records, reads the teams
//! document that `hosted.teams` names, connects the sign-in, and only then
//! binds the listen address.

use super::teams::{HostedTeams, hosted_teams, teams_kind};
use super::{Persisted, Signals, Stop, bind_failed, connect, serve};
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
use flare_board::BoardStore;
use flare_core::{Flares, IdentityKind, NamedRecipients};
use flare_server::{
    App, Brand, ContentHost, HostedSignIn, Limits, Listeners, Metrics, NoAccessRequests,
    PublicOrigin, Sharing, Site, UsagePage,
};
use std::net::SocketAddr;
use std::path::Path;

/// Serves the hosted site: connects its sign-in and checks its stores
/// before it binds.
pub(super) async fn hosted(
    root: &Path,
    store: BoardStore,
    hosted: Hosted,
    metrics: Metrics,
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
    let stores = match &sharing {
        Some(config) => {
            let stores = Stores::connect(&config.stores).await;
            Some(checked(stores, kind, &config.teams).await?)
        }
        None => None,
    };
    let teams = match (&sharing, &stores) {
        (Some(config), Some(stores)) => Some(hosted_teams(&config.teams, stores, kind).await?),
        _ => None,
    };
    let persisted = stores.as_ref().map(|stores| Persisted {
        sessions: stores.sessions.clone(),
        keys: stores.keys.clone(),
    });
    let sign_in = match sign_in {
        SignIn::Oidc {
            config,
            secret_file,
        } => Connected::Oidc(connect(config, &Secret::File(secret_file), persisted).await?),
        SignIn::Proxy(config) => Connected::Proxy(connect_proxy(config).await?),
    };
    if sharing.as_ref().is_some_and(|config| config.open_to_anyone) {
        tracing::warn!(
            "hosted.creators is \"anyone admitted\" under an anyone admit rule, so any account the issuer verifies can sign in and share"
        );
    }
    let mut content = None;
    let mut sealing = None;
    let mut usage_page = None;
    let sharing = match (sharing, stores, teams) {
        (Some(config), Some(stores), Some(teams)) => {
            usage_page = usage.map(|readers| {
                let page = UsagePage::new(stores.usage.clone(), *readers);
                // A teams document's teams are not in the table.
                match config.teams {
                    TeamsSource::Stored => page,
                    TeamsSource::File(_) | TeamsSource::Object(_) => page.without_teams(),
                }
            });
            // The `/cli/login` confirmation page seals its token under the
            // same keys, so any instance of the site can answer its post.
            sealing = Some(stores.keys.clone());
            content = config
                .content_origin
                .clone()
                .map(|origin| ContentHost::new(origin, stores.keys.clone()));
            Some(share_api(*config, stores, teams, admit, kind))
        }
        _ => None,
    };
    let start = Start {
        root,
        store,
        origin,
        listen,
        metrics,
        sharing,
        content,
        sealing,
        usage: usage_page,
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
struct Start<'a> {
    root: &'a Path,
    store: BoardStore,
    origin: PublicOrigin,
    listen: SocketAddr,
    metrics: Metrics,
    sharing: Option<HostedApi>,
    content: Option<ContentHost>,
    sealing: Option<DynamoSealingKeys>,
    usage: Option<UsagePage>,
    brand: Box<Brand>,
}

impl Start<'_> {
    /// Binds the listen address and serves the hosted site with `sign_in`.
    async fn serve<H: HostedSignIn>(self, sign_in: H) -> Result<(Served, Stop), Failed> {
        let mut signals = Signals::install()?;
        let listeners = Listeners::bind_hosted(self.listen)
            .map_err(|error| bind_failed(error, |_| HeldPort::Hosted))?;
        log::start();
        tracing::info!(
            board = %self.root.display(),
            origin = self.origin.as_str(),
            "flare serves this board as a hosted site behind a TLS proxy"
        );
        let site = Site::Hosted {
            origin: self.origin,
            sign_in,
        };
        let store = self.store;
        let app: App<_, _, _, _, H> =
            App::new(store.clone(), store.clone(), store, site, Limits::default())
                .with_metrics(self.metrics)
                .with_brand(*self.brand);
        let app = match self.sharing {
            Some(HostedApi::NotFound(sharing)) => app.with_sharing(sharing),
            Some(HostedApi::AskOwner(sharing)) => app.with_sharing(sharing),
            None => app,
        };
        let app = match self.content {
            Some(content) => app.with_content_host(content),
            None => app,
        };
        let app = match self.sealing {
            Some(keys) => app.with_sealing_keys(keys),
            None => app,
        };
        let app = match self.usage {
            Some(usage) => app.with_usage(usage),
            None => app,
        };
        serve(self.root, listeners, app, &mut signals).await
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
