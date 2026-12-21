//! A hosted test server: one plain-HTTP listener, as a TLS proxy would
//! reach it, with an origin from `PublicOrigin::loopback_http`, the fake
//! provider and memory stores. Requests name `localhost:<port>` as their
//! Host, which is the origin's authority. Behind a TLS front the origin is
//! `https://localhost:<front port>`, a browser reaches the server through
//! the front, and the tests' own requests still go to the listener.

use crate::fake_provider::{DOMAIN, Fake, HOME, connect, connect_domain, connect_with_deadline};
use crate::harness::{
    BINDING, Call, FixedSchemas, Pages, RECORD, Records, Reply, Switches, TestTime, cookie_pair,
    schemas, seed_page_in, stores,
};
use crate::tls_front::TlsFront;
use flare_auth_oidc::{Admit, OidcAuthenticator, Reach, TestClock};
use flare_core::PageStore as _;
use flare_core::memory::{
    MemoryCommentStore, MemoryCursorStore, MemoryGrantStore, MemoryResponseStore, MemorySequence,
    MemoryShareStore, MemoryTokenStore,
};
use flare_core::{ByIdentity, CreatorList, Flares, IdentityKind};
use flare_server::{App, Limits, Listeners, PublicOrigin, ServeError, Sharing, Site, Stopped};
use serde_json::json;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use url::Url;

/// The session cookie's name on a hosted server.
pub const SESSION: &str = "__Host-flare_session";
/// The kept-state cookie's name on a hosted server.
pub const KEPT: &str = "__Host-flare_oidc_state";
/// The page the tests read to probe the hosted site's checks: the Inbox,
/// which needs a signed-in person and calls no store.
pub const HOME_PATH: &str = "/inbox";

/// The app a hosted test server runs.
pub type HostedApp = App<Pages, Records, FixedSchemas, TestClock>;

/// Who the fake admits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admits {
    /// The allow-list: `ada@example.com` as `ada`, reaching the page `home`.
    AllowList,
    /// Every verified account of `example.com`, reaching the page `home`.
    Domain,
}

/// How a browser reaches a hosted test server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Front {
    /// Plain HTTP on the listener, at `http://localhost:<port>`.
    Plain,
    /// HTTPS through a [`TlsFront`], at `https://localhost:<front port>`.
    Tls,
}

/// A running hosted server.
#[derive(Debug)]
pub struct Hosted {
    /// The listener's port.
    pub port: u16,
    /// The Host that requests name: `localhost:<port>`, or the front's
    /// port behind a TLS front.
    pub authority: String,
    /// The public origin: `http://localhost:<port>`, or
    /// `https://localhost:<front port>` behind a TLS front.
    pub origin: String,
    /// The switches of the stores.
    pub switches: Switches,
    /// The page store.
    pub pages: Pages,
    /// The record store.
    pub records: Records,
    /// The fake provider.
    pub fake: Fake,
    /// The authenticator's clock.
    pub clock: TestClock,
    /// The server's clock.
    pub time: TestTime,
    /// The `Debug` output of the app, taken before it started serving.
    pub debug: String,
    app: HostedApp,
    shutdown: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<Result<Stopped, ServeError>>>,
}

impl Hosted {
    /// A hosted server with the default limits that admits the allow-list,
    /// with the page `home` published.
    pub async fn start() -> Self {
        Self::start_with(Admits::AllowList, None).await
    }

    /// A hosted server that admits the allow-list, with `limits`, the page
    /// `home` published, and `deadline` for each request to the provider.
    pub async fn start_with_deadline(deadline: Duration, limits: Limits) -> Self {
        let fake = Fake::start().await;
        let (oidc, clock) = connect_with_deadline(&fake, deadline).await;
        Self::serve(oidc, fake, clock, Some(limits), |app, _| app).await
    }

    /// A hosted server that admits the allow-list and has no share API, so
    /// the Inbox and every route under `/api/` answer 404.
    pub async fn start_without_share_api() -> Self {
        let fake = Fake::start().await;
        let (oidc, clock) = connect(&fake).await;
        let attach: Option<fn(HostedApp, u16) -> HostedApp> = None;
        Self::serve_with(Front::Plain, oidc, fake, clock, None, attach).await
    }

    /// A hosted server that admits `admits`, with `limits` or the default
    /// ones, and the page `home` published.
    pub async fn start_with(admits: Admits, limits: Option<Limits>) -> Self {
        Self::start_attached(admits, limits, |app| app).await
    }

    /// A hosted server that admits `admits`, whose app `attach` finishes,
    /// such as by adding the share API.
    pub async fn start_attached(
        admits: Admits,
        limits: Option<Limits>,
        attach: impl FnOnce(HostedApp) -> HostedApp,
    ) -> Self {
        Self::start_attached_at(admits, limits, |app, _| attach(app)).await
    }

    /// As [`Hosted::start_attached`], with `attach` given the listener's
    /// port, such as to name a second host on it.
    pub async fn start_attached_at(
        admits: Admits,
        limits: Option<Limits>,
        attach: impl FnOnce(HostedApp, u16) -> HostedApp,
    ) -> Self {
        Self::start_behind(Front::Plain, admits, limits, attach).await
    }

    /// As [`Hosted::start_attached_at`], reached by a browser through
    /// `front`.
    pub async fn start_behind(
        front: Front,
        admits: Admits,
        limits: Option<Limits>,
        attach: impl FnOnce(HostedApp, u16) -> HostedApp,
    ) -> Self {
        let fake = Fake::start().await;
        let (oidc, clock) = match admits {
            Admits::AllowList => connect(&fake).await,
            Admits::Domain => {
                fake.set_hd(Some(json!(DOMAIN)));
                connect_domain(&fake).await
            }
        };
        Self::serve_behind(front, oidc, fake, clock, limits, attach).await
    }

    /// A hosted server that signs people in with `oidc`, for a test that
    /// gives it stores of its own.
    pub async fn serve(
        oidc: OidcAuthenticator<TestClock>,
        fake: Fake,
        clock: TestClock,
        limits: Option<Limits>,
        attach: impl FnOnce(HostedApp, u16) -> HostedApp,
    ) -> Self {
        Self::serve_behind(Front::Plain, oidc, fake, clock, limits, attach).await
    }

    async fn serve_behind(
        front: Front,
        oidc: OidcAuthenticator<TestClock>,
        fake: Fake,
        clock: TestClock,
        limits: Option<Limits>,
        attach: impl FnOnce(HostedApp, u16) -> HostedApp,
    ) -> Self {
        let attach = |app: HostedApp, port: u16| attach(with_memory_sharing(app), port);
        Self::serve_with(front, oidc, fake, clock, limits, Some(attach)).await
    }

    async fn serve_with(
        front: Front,
        oidc: OidcAuthenticator<TestClock>,
        fake: Fake,
        clock: TestClock,
        limits: Option<Limits>,
        attach: Option<impl FnOnce(HostedApp, u16) -> HostedApp>,
    ) -> Self {
        let listeners = Listeners::bind_hosted(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).unwrap();
        let port = listeners.port();
        let tls = (front == Front::Tls).then(TlsFront::bind);
        let (authority, public) = match &tls {
            None => {
                let authority = format!("localhost:{port}");
                let public = PublicOrigin::loopback_http(&format!("http://{authority}")).unwrap();
                (authority, public)
            }
            Some(tls) => {
                let authority = format!("localhost:{}", tls.port);
                let public =
                    PublicOrigin::try_from(format!("https://{authority}").as_str()).unwrap();
                (authority, public)
            }
        };
        let origin = public.as_str().to_owned();
        if let Some(tls) = tls {
            tls.forward_to(port);
        }
        let (pages, records, switches) = stores();
        let app = App::new(
            pages.clone(),
            records.clone(),
            schemas(),
            Site::Hosted {
                origin: public,
                sign_in: oidc,
            },
            limits.unwrap_or_default(),
        );
        let time = TestTime::default();
        let app = app.with_clock(time.clone());
        let app = match attach {
            Some(attach) => attach(app, port),
            None => app,
        };
        let debug = format!("{app:?}");
        let kept = app.clone();
        let (sender, receiver) = oneshot::channel::<()>();
        #[expect(
            clippy::disallowed_methods,
            reason = "the test server's task is joined by Hosted::stop or ends with the test's runtime"
        )]
        let task = tokio::spawn(listeners.serve(app, async {
            let _ = receiver.await;
        }));
        let hosted = Self {
            port,
            authority,
            origin,
            switches,
            pages,
            records,
            fake,
            clock,
            time,
            debug,
            app: kept,
            shutdown: Some(sender),
            task: Some(task),
        };
        seed_page_in(&hosted.pages, HOME, "<p>{{task.title}}</p>", &[]).await;
        hosted
    }

    /// Publishes the page `name`.
    pub async fn seed_page(&self, name: &str) {
        seed_page_in(&self.pages, name, "<p>{{task.title}}</p>", &[]).await;
    }

    /// Publishes `PAGE`, seeds `RECORD` and saves `BINDING`.
    pub async fn seed_binding(&self) {
        let version = seed_page_in(&self.pages, crate::harness::PAGE, "<p>x</p>", &["title"]).await;
        self.records
            .store
            .seed(
                flare_core::RecordPath::try_from(RECORD).unwrap(),
                flare_core::RecordType::try_from(crate::harness::TASK).unwrap(),
                flare_core::RecordBody::try_from(crate::harness::BODY).unwrap(),
            )
            .unwrap();
        let binding = crate::harness::binding(BINDING, crate::harness::PAGE, &version, RECORD);
        self.pages
            .store
            .save_binding(binding, &*self.records.store)
            .await
            .unwrap();
    }

    /// The `Debug` output of the app now, with every session, token and
    /// code it holds.
    pub fn debug_now(&self) -> String {
        format!("{:?}", self.app)
    }

    /// A request with the origin's Host.
    pub fn request(&self, method: &str, path: &str) -> Call {
        Call::new(self.port, method, path, &self.authority, &self.origin)
    }

    /// A GET with the origin's Host.
    pub fn get(&self, path: &str) -> Call {
        self.request("GET", path)
    }

    /// Starts a sign-in that returns to `/inbox`: the reply, the provider
    /// URL and the kept-state cookie pair.
    pub async fn start_sign_in(&self) -> (Reply, Url, String) {
        let reply = self.get("/auth/oidc/start?return_to=/inbox").send().await;
        assert_eq!(reply.status, 303, "{}", reply.body);
        let location = Url::parse(reply.header("location").unwrap()).unwrap();
        let kept = cookie_pair(&reply, KEPT).expect("a kept-state cookie");
        (reply, location, kept)
    }

    /// The callback request with the provider's answer `query`.
    pub fn callback(&self, query: &str) -> Call {
        self.get(&format!("/auth/oidc/callback?{query}"))
    }

    /// Signs a browser in and returns the callback's reply. The browser
    /// sends `cookies` beside the kept state.
    pub async fn sign_in_reply(&self, cookies: &[&str]) -> Reply {
        let (_, location, kept) = self.start_sign_in().await;
        let mut sent = vec![kept.as_str()];
        sent.extend_from_slice(cookies);
        self.callback(&self.fake.approve(&location))
            .cookie(&sent.join("; "))
            .send()
            .await
    }

    /// Signs a browser in and returns its session cookie pair.
    pub async fn sign_in(&self) -> String {
        self.sign_in_beside(&[]).await
    }

    /// Signs a browser in that holds `cookies` and returns its new session
    /// cookie pair.
    pub async fn sign_in_beside(&self, cookies: &[&str]) -> String {
        let reply = self.sign_in_reply(cookies).await;
        assert_eq!(reply.status, 303, "{}", reply.body);
        cookie_pair(&reply, SESSION).expect("a session cookie")
    }

    /// Signs the domain account `<name>@example.com` in and returns its
    /// session cookie pair.
    pub async fn sign_in_as(&self, name: &str) -> String {
        self.fake.set_email(&format!("{name}@{DOMAIN}"));
        self.sign_in().await
    }

    /// The status of a read of `/inbox` with `cookie`.
    pub async fn read_home(&self, cookie: &str) -> u16 {
        self.read_home_reply(cookie).await.status
    }

    /// A read of `/inbox`, a page that needs a signed-in person, with
    /// `cookie`.
    pub async fn read_home_reply(&self, cookie: &str) -> Reply {
        self.get(HOME_PATH).cookie(cookie).send().await
    }

    /// Resolves the shutdown future and waits for `serve` to return.
    pub async fn stop(&mut self) -> Stopped {
        if let Some(sender) = self.shutdown.take() {
            let _ = sender.send(());
        }
        let task = self.task.take().expect("the server is running");
        tokio::time::timeout(Duration::from_secs(30), task)
            .await
            .expect("serve returns")
            .unwrap()
            .unwrap()
    }

    /// Waits at most `limit` for `serve` to return by itself, and says
    /// whether it did.
    pub async fn returns_within(&mut self, limit: Duration) -> bool {
        let task = self.task.as_mut().expect("the server is running");
        tokio::time::timeout(limit, task).await.is_ok()
    }
}

/// `app` with the share API on empty memory stores, under an admit rule
/// that admits anyone the sign-in admits, so the Inbox page is served. A
/// test that attaches a share API of its own replaces this one.
fn with_memory_sharing(app: HostedApp) -> HostedApp {
    let sequence = MemorySequence::new();
    let flares = Flares::new(
        MemoryShareStore::new(),
        MemoryGrantStore::new(),
        MemoryResponseStore::with_sequence(sequence.clone()),
        MemoryCommentStore::with_sequence(sequence),
        MemoryCursorStore::new(),
        CreatorList::only(Vec::new()),
    );
    app.with_sharing(Sharing::new(
        flares,
        MemoryTokenStore::new(),
        ByIdentity(IdentityKind::Email),
        Admit::Anyone(Reach::Everything),
    ))
}
