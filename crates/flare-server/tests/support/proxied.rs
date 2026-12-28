//! A hosted test server behind a single sign-on proxy: the site signs
//! people in with the proxy's signed token, from the fake proxy issuer of
//! flare-auth-oidc's tests, and serves the share API on memory stores. The
//! admit rule is the fake's allow-list, which admits `ada@example.com`.

use crate::fake_proxy::{COOKIE, FakeProxy, allow_list};
use crate::faulty::{FaultyRecipients, FaultySeen, FaultyShares, FaultyTokens};
use crate::harness::{Call, cookie_pair};
use flare_auth_oidc::{Admit, ProxyAuthenticator, ProxyConfig, ProxyLink, TestClock};
use flare_core::memory::{
    MemoryAccessRequests, MemoryCommentStore, MemoryCursorStore, MemoryGrantStore,
    MemoryResponseStore, MemorySealingKeys, MemorySeenStore, MemoryShareDeletes, MemoryShareStore,
    MemoryTokenStore,
};
use flare_core::{CreatorList, Email, Flares};
use flare_server::{App, Limits, Listeners, PublicOrigin, ServeError, Sharing, Site, Stopped};
use serde_json::json;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

/// The proxy's sign-in page that a reader with no cookie is linked to.
pub const SIGN_IN: &str = "https://sso.example.com/sign-in";
/// The proxy's sign-out address.
pub const SIGN_OUT: &str = "https://sso.example.com/sign-out";
/// The loopback port the tests name as the CLI's.
pub const CLI_PORT: u16 = 47_124;
/// The state the tests name as the CLI's.
pub const STATE: &str = "proxystate0123456789abcdef";

/// The app a proxied test server runs.
pub type ProxiedApp = App<TestClock, ProxyAuthenticator<TestClock>>;

/// A running hosted server behind the fake proxy.
#[derive(Debug)]
pub struct Proxied {
    /// The Host that requests name: `localhost:<port>`.
    pub authority: String,
    /// The public origin: `http://localhost:<port>`.
    pub origin: String,
    /// The fake proxy issuer.
    pub fake: FakeProxy,
    /// The store the API keeps its login codes and tokens in.
    pub tokens: Arc<MemoryTokenStore>,
    port: u16,
    _shutdown: oneshot::Sender<()>,
    _task: JoinHandle<Result<Stopped, ServeError>>,
}

impl Proxied {
    /// A server whose proxy links to [`SIGN_IN`] and [`SIGN_OUT`].
    pub async fn start() -> Self {
        Self::start_with(|config| {
            config
                .with_sign_in_url(ProxyLink::try_from(SIGN_IN).unwrap())
                .with_sign_out_url(ProxyLink::try_from(SIGN_OUT).unwrap())
        })
        .await
    }

    /// A server whose proxy config `edit` finishes.
    pub async fn start_with(edit: impl FnOnce(ProxyConfig) -> ProxyConfig) -> Self {
        Self::launch(edit, Admit::Emails(allow_list())).await
    }

    /// The server of [`Proxied::start_with`], whose share API has the admit
    /// rule `admit` in place of the proxy sign-in's own.
    pub async fn launch(edit: impl FnOnce(ProxyConfig) -> ProxyConfig, admit: Admit) -> Self {
        let tokens = Arc::new(MemoryTokenStore::default());
        Self::launch_on(edit, (Admit::Emails(allow_list()), admit), tokens).await
    }

    /// A server whose proxy sign-in has the first admit rule of `rules`
    /// and whose share API has the second, and which keeps its login codes
    /// and tokens in `tokens`, so a second server can read what a first
    /// wrote.
    pub async fn launch_on(
        edit: impl FnOnce(ProxyConfig) -> ProxyConfig,
        (sign_in, admit): (Admit, Admit),
        tokens: Arc<MemoryTokenStore>,
    ) -> Self {
        let fake = FakeProxy::start().await;
        let (proxy, _clock) = fake.connect_config(edit(fake.config(sign_in))).await;
        let listeners = Listeners::bind_hosted(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).unwrap();
        let port = listeners.port();
        let authority = format!("localhost:{port}");
        let origin = format!("http://{authority}");
        let public = PublicOrigin::loopback_http(&origin).unwrap();
        let site = Site::Hosted {
            origin: public,
            sign_in: proxy,
        };
        let app: ProxiedApp = App::new(site, Limits::default());
        let app = app
            .with_sharing(share_api(admit, Arc::clone(&tokens)))
            .with_sealing_keys(MemorySealingKeys::new());
        let (sender, receiver) = oneshot::channel::<()>();
        let task = tokio::spawn(listeners.serve(app, async {
            let _ = receiver.await;
        }));
        Self {
            authority,
            origin,
            fake,
            tokens,
            port,
            _shutdown: sender,
            _task: task,
        }
    }

    /// A request with the origin's Host.
    pub fn request(&self, method: &str, path: &str) -> Call {
        Call::new(self.port, method, path, &self.authority, &self.origin)
    }

    /// A GET with the origin's Host.
    pub fn get(&self, path: &str) -> Call {
        self.request("GET", path)
    }

    /// The Cookie header value that carries `token` as the proxy sets it.
    pub fn cookie(token: &str) -> String {
        format!("{COOKIE}={token}")
    }

    /// A flare token for the person whose proxy token is `token`, the way
    /// `flare login` gets one: `/cli/login` with the proxy's cookie, then
    /// the code exchange.
    pub async fn flare_token(&self, token: &str) -> String {
        let request = |method: &str, path: &str| self.request(method, path);
        let query = crate::harness::cli_query_for(CLI_PORT, STATE);
        let (_, allowed) =
            crate::harness::confirm_at(&request, &query, &Self::cookie(token), "allow").await;
        let code = crate::harness::code_at(&allowed, CLI_PORT, STATE);
        let body = json!({ "code": code, "label": "test" }).to_string();
        let exchanged = self
            .request("POST", "/api/tokens/exchange")
            .body("application/json", body.into_bytes())
            .send()
            .await;
        assert_eq!(exchanged.status, 201, "{}", exchanged.body);
        let issued = crate::harness::body::Json::of(&exchanged.body);
        issued["token"].as_str().unwrap().to_owned()
    }
}

impl Proxied {
    /// Shares a Markdown flare with the bearer `token`, which must succeed,
    /// and returns its id.
    pub async fn share(&self, token: &str) -> String {
        let body = json!({
            "title": "Notes",
            "format": "markdown",
            "content": "# Notes\n",
            "with": [],
            "re": [],
        })
        .to_string();
        let reply = self
            .request("POST", "/api/shares")
            .bearer(token)
            .body("application/json", body.into_bytes())
            .send()
            .await;
        assert_eq!(reply.status, 201, "{}", reply.body);
        let shared = crate::harness::body::Json::of(&reply.body);
        shared["share"]["id"].as_str().unwrap().to_owned()
    }
}

/// The share API on memory stores, under the admit rule `admit`, where the
/// one person of the fake's allow-list may share.
fn share_api(
    admit: Admit,
    tokens: Arc<MemoryTokenStore>,
) -> Sharing<
    FaultyShares,
    MemoryGrantStore,
    MemoryResponseStore,
    MemoryCommentStore,
    MemoryCursorStore,
    FaultyTokens,
    FaultyRecipients,
    flare_core::NoTeams,
    CreatorList,
    flare_server::NoFiles,
    FaultySeen,
> {
    let creators = CreatorList::only(vec![
        Email::try_from(crate::fake_proxy::EMAIL).unwrap().into(),
    ]);
    let flares = Flares::new(
        FaultyShares::default(),
        MemoryGrantStore::new(),
        MemoryResponseStore::new(),
        MemoryCommentStore::new(),
        MemoryCursorStore::new(),
        creators,
    );
    Sharing::new(
        flares,
        FaultyTokens {
            inner: tokens,
            ..FaultyTokens::default()
        },
        FaultyRecipients::default(),
        admit,
    )
    .with_seen(FaultySeen::default())
    .with_deletes(no_shares_to_delete())
}

/// A delete store over empty memory stores, which holds no share, so a
/// delete answers as for a missing share and no route answers unavailable.
pub fn no_shares_to_delete() -> MemoryShareDeletes {
    MemoryShareDeletes::new(
        &MemoryShareStore::new(),
        &MemoryGrantStore::new(),
        &MemoryCommentStore::new(),
        &MemoryAccessRequests::new(),
        &MemoryResponseStore::new(),
        &MemorySeenStore::new(),
    )
}

/// The cookie pair `name` that `reply` sets, if any.
pub fn set_cookie(reply: &crate::harness::Reply, name: &str) -> Option<String> {
    cookie_pair(reply, name)
}
