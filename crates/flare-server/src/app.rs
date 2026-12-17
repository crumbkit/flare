//! [`App`]: the stores, the site, the limits and the in-memory tables that
//! every request shares.

use crate::brand::{Brand, Branding};
use crate::clock::{Clock, SystemClock};
use crate::content::ContentHost;
use crate::forms::Forms;
use crate::handlers;
use crate::handover::Handover;
use crate::limits::Limits;
use crate::login_page::LoginPages;
use crate::metrics::{Event, Metrics, StatusClass};
use crate::problem::{Code, Problem};
use crate::reply::Reply;
use crate::routes;
use crate::schemas::Schemas;
use crate::sharing::{Api, Sharing};
use crate::sign_in::HostedSignIn;
use crate::site::{Site, SiteKind};
use crate::tasks;
use bytes_alias::Body;
use flare_auth_oidc::{Clock as OidcClock, OidcAuthenticator, SystemClock as OidcSystemClock};
use flare_core::{
    AccessRequests, CommentStore, Creators, CursorStore, FileStore, GrantStore, RecipientStore,
    Recipients, ResponseStore, SeenStore, ShareStore, Teams, TokenStore,
};
use flare_core::{PageStore, RecordStore, SealingKeys};
use http::HeaderMap;
use hyper::body::Incoming;
use hyper::{Request, Response};
use slot::Slot;
use std::fmt;
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Instant;
use tokio::sync::{Semaphore, SemaphorePermit};

mod housekeeping;
pub(crate) mod slot;
mod usage;

/// The reply body type every route answers with.
pub(crate) mod bytes_alias {
    /// A whole reply body in memory.
    pub(crate) type Body = http_body_util::Full<hyper::body::Bytes>;
}

/// Which listener a request arrived on.
#[derive(Debug, Clone)]
pub(crate) enum Kind {
    /// The launch host.
    Launch,
    /// The sign-in host, `localhost:<port>`.
    Oidc {
        /// The port its Host header must name.
        port: u16,
    },
    /// The hosted site's one listener.
    Hosted,
}

/// The path of the OpenID Connect callback, which waits for a slot of
/// [`Limits::token_calls`] before it takes its in-work slot.
const CALLBACK: &str = "/auth/oidc/callback";

/// Everything a request needs. Clones share it. `H` is the hosted site's
/// sign-in, flare's own OpenID Connect sign-in unless the site holds
/// another.
pub struct App<P, R, S, K: OidcClock = OidcSystemClock, H: HostedSignIn<K> = OidcAuthenticator<K>> {
    shared: Arc<Shared<P, R, S, K, H>>,
}

impl<P, R, S, K: OidcClock, H: HostedSignIn<K>> Clone for App<P, R, S, K, H> {
    fn clone(&self) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
        }
    }
}

/// The state behind an [`App`].
pub(crate) struct Shared<P, R, S, K: OidcClock, H: HostedSignIn<K>> {
    pub(crate) pages: P,
    pub(crate) records: R,
    pub(crate) schemas: S,
    pub(crate) site: Site<K, H>,
    pub(crate) limits: Limits,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) forms: Forms,
    pub(crate) handover: Handover,
    pub(crate) sharing: Option<Arc<dyn Api>>,
    pub(crate) usage: Option<Arc<crate::usage::UsagePage>>,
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
    oidc_origin: OnceLock<String>,
    last_request: Mutex<Instant>,
    next_request: AtomicU64,
}

impl<P, R, S, K, H> App<P, R, S, K, H>
where
    P: PageStore + 'static,
    R: RecordStore + 'static,
    S: Schemas + 'static,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    /// An app over the page store `pages`, the record store `records` and
    /// the schemas `schemas`, serving `site` and keeping to `limits`.
    #[must_use]
    pub fn new(pages: P, records: R, schemas: S, site: Site<K, H>, limits: Limits) -> Self {
        let oidc_origin = OnceLock::new();
        if let Some(origin) = site.origin() {
            let _ = oidc_origin.set(origin.as_str().to_owned());
        }
        let shared = Shared {
            forms: Forms::new(limits.form_tokens, limits.form_token_life),
            handover: Handover::new(limits.handover_codes, limits.handover_life),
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
            content: None,
            login_pages: None,
            metrics: Metrics::default(),
            brand: Branding::default().for_site(site.kind()),
            pages,
            records,
            schemas,
            site,
            limits,
            clock: Arc::new(SystemClock),
            oidc_origin,
            last_request: Mutex::new(Instant::now()),
            next_request: AtomicU64::new(1),
        };
        Self {
            shared: Arc::new(shared),
        }
    }

    /// The same app reading time from `clock`. Call it before cloning the
    /// app; on a cloned app it changes nothing.
    #[must_use]
    pub fn with_clock(mut self, clock: impl Clock) -> Self {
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
            shared.brand = Branding::new(brand).for_site(shared.site.kind());
        }
        self
    }

    pub(crate) fn limits(&self) -> &Limits {
        &self.shared.limits
    }

    /// Which site the app serves.
    pub(crate) fn site(&self) -> SiteKind {
        self.shared.site.kind()
    }

    /// When the idle period ends unless a request arrives, on the local
    /// site; `None` on the hosted site, which never exits by itself.
    pub(crate) fn idle_deadline(&self) -> Option<Instant> {
        if self.site() == SiteKind::Hosted {
            return None;
        }
        let last = *self
            .shared
            .last_request
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        Some(last + self.shared.limits.idle_exit)
    }

    pub(crate) fn idle_passed(&self) -> bool {
        self.idle_deadline()
            .is_some_and(|deadline| Instant::now() >= deadline)
    }

    pub(crate) fn touch(&self) -> u64 {
        *self
            .shared
            .last_request
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Instant::now();
        self.shared.next_request.fetch_add(1, Ordering::Relaxed)
    }

    /// Answers one request.
    pub(crate) async fn respond(
        &self,
        kind: Kind,
        peer: IpAddr,
        request: Request<Incoming>,
    ) -> Response<Body> {
        let id = self.touch();
        let started = Instant::now();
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
                let work = tasks::caught(handlers::handle(shared, &slot, kind, peer, request));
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
        let millis = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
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
        reply.into_response(self.site())
    }

    /// Records that the sign-in host listens on `port`, so the 401 document
    /// links to its start route.
    pub(crate) fn serve_sign_in_on(&self, port: u16) {
        let _ = self
            .shared
            .oidc_origin
            .set(format!("http://localhost:{port}"));
    }
}

impl<P, R, S, K: OidcClock, H: HostedSignIn<K>> Shared<P, R, S, K, H> {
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
            let origin = self.site.origin().map_or("", |origin| origin.as_str());
            return problem.api_reply(origin);
        }
        problem.reply(headers, &self.brand)
    }

    /// The sign-in host's origin, when it listens.
    pub(crate) fn oidc_origin(&self) -> Option<&str> {
        self.oidc_origin.get().map(String::as_str)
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

impl<P, R, S, K: OidcClock, H: HostedSignIn<K>> fmt::Debug for App<P, R, S, K, H> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("App")
            .field("site", &self.shared.site)
            .field("limits", &self.shared.limits)
            .finish_non_exhaustive()
    }
}
