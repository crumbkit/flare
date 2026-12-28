//! [`App`]: the stores, the site, the limits and the in-memory tables that
//! every request shares.

use crate::brand::{Brand, Branding};
use crate::content::ContentHost;
use crate::handlers;
use crate::limits::Limits;
use crate::login_page::LoginPages;
use crate::metrics::{Event, Metrics, StatusClass};
use crate::problem::{Code, Problem};
use crate::reply::Reply;
use crate::routes;
use crate::sharing::{Api, Sharing};
use crate::sign_in::HostedSignIn;
use crate::site::Site;
use crate::tasks;
use bytes_alias::Body;
use crumbkit_clock::{Clock, SystemClock};
use flare_auth_oidc::{Clock as OidcClock, OidcAuthenticator, SystemClock as OidcSystemClock};
use flare_core::SealingKeys;
use flare_core::{
    AccessRequests, CommentStore, Creators, CursorStore, FileStore, GrantStore, RecipientStore,
    Recipients, ResponseStore, SeenStore, ShareStore, Teams, TokenStore,
};
use http::HeaderMap;
use hyper::body::Incoming;
use hyper::{Request, Response};
use slot::Slot;
use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::{Semaphore, SemaphorePermit};
use tracing::Instrument as _;

pub(crate) mod slot;
mod usage;

/// The reply body type every route answers with.
pub(crate) mod bytes_alias {
    /// A whole reply body in memory.
    pub(crate) type Body = http_body_util::Full<hyper::body::Bytes>;
}

/// The path of the OpenID Connect callback, which waits for a slot of
/// [`Limits::token_calls`] before it takes its in-work slot.
const CALLBACK: &str = "/auth/oidc/callback";

/// Everything a request needs. Clones share it. `H` is the hosted site's
/// sign-in, flare's own OpenID Connect sign-in unless the site holds
/// another.
pub struct App<K: OidcClock = OidcSystemClock, H: HostedSignIn<K> = OidcAuthenticator<K>> {
    shared: Arc<Shared<K, H>>,
}

impl<K: OidcClock, H: HostedSignIn<K>> Clone for App<K, H> {
    fn clone(&self) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
        }
    }
}

/// The state behind an [`App`].
pub(crate) struct Shared<K: OidcClock, H: HostedSignIn<K>> {
    pub(crate) site: Site<H>,
    /// The clock of the site's sign-in, which names the type of
    /// [`OidcAuthenticator`] that `H` defaults to.
    sign_in_clock: PhantomData<fn() -> K>,
    pub(crate) limits: Limits,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) sharing: Option<Arc<dyn Api>>,
    pub(crate) usage: Option<Arc<crate::usage::UsagePage>>,
    /// The check that `GET /ready` runs, when the site has one.
    pub(crate) ready: Option<crate::ready::Ready>,
    pub(crate) content: Option<ContentHost>,
    /// The keys that seal `/cli/login` confirmation pages, and the pages
    /// this instance took.
    pub(crate) login_pages: Option<LoginPages>,
    pub(crate) metrics: Metrics,
    pub(crate) brand: Branding,
    pub(crate) in_work: Semaphore,
    token_calls: Semaphore,
    /// Callbacks that hold or wait for a slot of `token_calls`: at most
    /// [`Limits::token_calls`] plus [`Limits::token_waiters`].
    token_queue: Semaphore,
    /// Requests to routes that need a sign-in whose bodies are being read:
    /// at most [`Limits::body_reads`].
    pub(crate) body_reads: Semaphore,
    /// Requests to routes that need no sign-in whose bodies are being read:
    /// at most [`Limits::open_body_reads`].
    pub(crate) open_body_reads: Semaphore,
    /// Usage page requests that wait for a first count: at most
    /// [`Limits::usage_waiters`].
    pub(crate) usage_waiters: Semaphore,
    /// The deletes of shares that outlast the request that began them.
    pub(crate) deletes: tasks::Background,
    /// The shares whose delete runs, each of which runs once at a time.
    pub(crate) deleting: Arc<std::sync::Mutex<std::collections::HashSet<flare_core::ShareId>>>,
    next_request: AtomicU64,
}

impl<K, H> App<K, H>
where
    K: OidcClock,
    H: HostedSignIn<K>,
{
    /// An app serving `site` and keeping to `limits`.
    #[must_use]
    pub fn new(site: Site<H>, limits: Limits) -> Self {
        let shared = Shared {
            sign_in_clock: PhantomData,
            in_work: Semaphore::new(limits.in_work),
            token_calls: Semaphore::new(limits.token_calls),
            token_queue: Semaphore::new(
                limits
                    .token_calls
                    .saturating_add(limits.token_waiters)
                    .min(Semaphore::MAX_PERMITS),
            ),
            usage_waiters: Semaphore::new(limits.usage_waiters.min(Semaphore::MAX_PERMITS)),
            body_reads: Semaphore::new(limits.body_reads.min(Semaphore::MAX_PERMITS)),
            open_body_reads: Semaphore::new(limits.open_body_reads.min(Semaphore::MAX_PERMITS)),
            sharing: None,
            usage: None,
            ready: None,
            content: None,
            login_pages: None,
            metrics: Metrics::default(),
            brand: Branding::default(),
            site,
            limits,
            clock: Arc::new(SystemClock),
            next_request: AtomicU64::new(1),
            deletes: tasks::Background::default(),
            deleting: Arc::default(),
        };
        Self {
            shared: Arc::new(shared),
        }
    }

    /// The same app answering `GET /ready` from `readiness`: 200 while the
    /// stores it checks answer, and 503 `server::not_ready` while one does
    /// not. Without it `/ready` always answers 200. Call it before cloning
    /// the app; on a cloned app it changes nothing.
    #[must_use]
    pub fn with_readiness(mut self, readiness: impl flare_core::Readiness + 'static) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.ready = Some(crate::ready::Ready::new(readiness));
        }
        self
    }

    /// The same app reading time from `clock`. Call it before cloning the
    /// app; on a cloned app it changes nothing.
    #[must_use]
    pub fn with_clock(mut self, clock: impl Clock + 'static) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.clock = Arc::new(clock);
        }
        self
    }

    /// The same app serving the share API from `sharing` on the hosted
    /// site. Call it before cloning the app; on a cloned app it changes
    /// nothing.
    #[must_use]
    #[expect(
        clippy::type_complexity,
        reason = "Sharing takes one type parameter for each store it holds, thirteen in all"
    )]
    pub fn with_sharing<SS, G, RS, CS, US, T, X, M, W, FS, SE, PR, AR>(
        mut self,
        sharing: Sharing<SS, G, RS, CS, US, T, X, M, W, FS, SE, PR, AR>,
    ) -> Self
    where
        SS: ShareStore + 'static,
        G: GrantStore + 'static,
        RS: ResponseStore + 'static,
        CS: CommentStore + 'static,
        US: CursorStore + 'static,
        T: TokenStore + 'static,
        X: Recipients + 'static,
        M: Teams + 'static,
        W: Creators + 'static,
        FS: FileStore + 'static,
        SE: SeenStore + 'static,
        PR: RecipientStore + 'static,
        AR: AccessRequests + 'static,
    {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.sharing = Some(Arc::new(sharing));
        }
        self
    }

    /// The same app serving uploaded HTML shares from `content`, a second
    /// hostname on the hosted site. Without it the site refuses HTML
    /// uploads and answers 403 `request::host` for any host but its own.
    /// Call it before cloning the app; on a cloned app it changes nothing.
    #[must_use]
    pub fn with_content_host(mut self, content: ContentHost) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.content = Some(content);
        }
        self
    }

    /// The same app sealing the tokens of `/cli/login` confirmation pages
    /// under keys from `keys`, so that any instance sharing the keys can
    /// answer a page's post. Without it the confirmation page answers 503
    /// `forms::unavailable`. Call it before cloning the app; on a cloned
    /// app it changes nothing.
    #[must_use]
    pub fn with_sealing_keys(mut self, keys: impl SealingKeys + 'static) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.login_pages = Some(LoginPages::new(keys));
        }
        self
    }

    /// The same app writing a metric line for each counted event when
    /// `metrics` is on. Call it before cloning the app; on a cloned app it
    /// changes nothing.
    #[must_use]
    pub fn with_metrics(mut self, metrics: Metrics) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.metrics = metrics;
        }
        self
    }

    /// The same app drawing every page with `brand`: its name, logos,
    /// header links and accent. Call it before cloning the app; on a cloned
    /// app it changes nothing.
    #[must_use]
    pub fn with_brand(mut self, brand: Brand) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.brand = Branding::new(brand);
        }
        self
    }

    /// Aborts the deletes still running and waits for each to end. A
    /// delete stopped here keeps its mark, so its share stays unreadable
    /// until the owner or `flare files sweep` finishes it. `serve` calls it
    /// before it returns.
    pub(crate) async fn stop_deletes(&self) {
        self.shared.deletes.abort().await;
    }

    pub(crate) fn limits(&self) -> &Limits {
        &self.shared.limits
    }

    pub(crate) fn touch(&self) -> u64 {
        self.shared.next_request.fetch_add(1, Ordering::Relaxed)
    }

    /// Answers one request.
    pub(crate) async fn respond(&self, request: Request<Incoming>) -> Response<Body> {
        let id = self.touch();
        let started = crumbkit_clock::now();
        let method = request.method().clone();
        let headers = request.headers().clone();
        let uri = request.uri().clone();
        let shared = &self.shared;
        let refuse = |code: Code| shared.refuse(uri.path(), &headers, &code.into());
        // A callback holds a token request for up to its deadline, so it
        // takes a slot of the callback budget before an in-work slot, and
        // anonymous callbacks cannot take every reader's slot.
        let budget = if uri.path() == CALLBACK {
            shared.callback_slot().await.map(Some)
        } else {
            Some(None)
        };
        let held = budget.and_then(|budget| Some((budget, Slot::take(&shared.in_work)?)));
        let (reply, route) = match held {
            None => (refuse(Code::ServerBusy), "-"),
            Some((_budget, slot)) => {
                // Every event the handler logs, a store's warning included,
                // carries the request's id in this span; work it starts on
                // another task enters the span there (SVC-9).
                let span = tracing::info_span!("request", request_id = id);
                let handled = handlers::handle(shared, &slot, request).instrument(span);
                // Each store call takes its time from what remains of the
                // request's own limit (BASE-34).
                let deadline = crumbkit_clock::now() + shared.limits.request_time;
                let work = tasks::caught(flare_core::deadline::serving(deadline, handled));
                match tasks::within(shared.limits.request_time, work).await {
                    Some(Ok(answer)) => answer,
                    Some(Err(tasks::Panicked)) => {
                        tracing::error!(request = id, "a handler panicked; answered 500");
                        (refuse(Code::Fault), "-")
                    }
                    None => (refuse(Code::Deadline), "-"),
                }
            }
        };
        let millis = u64::try_from(crumbkit_clock::since(started).as_millis()).unwrap_or(u64::MAX);
        tracing::info!(
            request = id,
            method = %method,
            route,
            status = reply.status().as_u16(),
            ms = millis,
            "served"
        );
        shared.count(Event::Request {
            route,
            status: StatusClass::of(reply.status().as_u16()),
        });
        reply.into_response()
    }
}

impl<K: OidcClock, H: HostedSignIn<K>> Shared<K, H> {
    /// Writes the metric line of `event`, when metrics are on.
    pub(crate) fn count(&self, event: Event) {
        self.metrics.record(event, self.clock.wall());
    }

    /// The reply of `problem` to a request for `path` with `headers`: the
    /// share API's problem document on a path under `/api/`, and the page's
    /// refusal on any other. Every [`Problem`] of a request whose path may
    /// be under `/api/` becomes a reply here, so one place decides which
    /// list of codes the path answers from.
    pub(crate) fn refuse(&self, path: &str, headers: &HeaderMap, problem: &Problem) -> Reply {
        if routes::is_api(path) {
            return problem.api_reply(self.site.origin().as_str());
        }
        problem.reply(headers, &self.brand)
    }

    /// A slot of the callback budget, with the callback's place in the
    /// queue. It is `None` at once when [`Limits::token_waiters`] callbacks
    /// already wait for a slot, and `None` when no slot frees within
    /// [`Limits::token_wait`]. Tokio's semaphore hands slots out in the
    /// order callbacks asked for them, so a callback waits only behind the
    /// callbacks that arrived before it.
    async fn callback_slot(&self) -> Option<CallbackSlot<'_>> {
        let queued = self.token_queue.try_acquire().ok()?;
        let slot = tasks::within(self.limits.token_wait, self.token_calls.acquire())
            .await?
            .ok()?;
        Some((queued, slot))
    }
}

/// A callback's place in the budget's queue and its slot, released together
/// when the callback answers.
type CallbackSlot<'a> = (SemaphorePermit<'a>, SemaphorePermit<'a>);

impl<K: OidcClock, H: HostedSignIn<K>> fmt::Debug for App<K, H> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("App")
            .field("site", &self.shared.site)
            .field("limits", &self.shared.limits)
            .finish_non_exhaustive()
    }
}
