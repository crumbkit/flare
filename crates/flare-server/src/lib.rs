//! flare's HTTP server: the hosted site behind a TLS-terminating proxy,
//! its sign-in and its share API.
//!
//! The server reads no environment variable and starts no process. Its
//! caller, the `flare` binary, builds the stores and a [`Site`] and hands
//! them to [`App::new`], binds with [`Listeners::bind_hosted`], and calls
//! [`Listeners::serve`].
//!
//! # The site and its listener
//!
//! [`Site::Hosted`] is one plain-HTTP listener behind a TLS proxy, serving
//! one [`PublicOrigin`] and signing people in through a [`HostedSignIn`]:
//! flare's [`OidcAuthenticator`](flare_auth_oidc::OidcAuthenticator) by
//! default, or the signed token of a single sign-on proxy through
//! [`ProxyAuthenticator`](flare_auth_oidc::ProxyAuthenticator). It runs
//! `hosted.rs`'s checks (the Host, the Origin of a non-GET request, the
//! exact cookie that the sign-in names, `__Host-flare_session` for OpenID
//! Connect, and no Authorization header), then the cross-site rule, and
//! serves the routes of the table in `routes.rs`: `/up`, `/ready`, which
//! answers 503 while a store that [`App::with_readiness`] checks does not
//! answer, the stylesheet,
//! `/`, which leads to the Inbox, the pages of the share API, and
//! `/auth/oidc/start` and `/auth/oidc/callback` when the sign-in is OpenID
//! Connect. It reads no unsigned identity header. It sets only `__Host-`
//! cookies and writes no file.
//!
//! # The share API
//!
//! [`App::with_sharing`] adds the share API to the hosted site:
//! `/cli/login`, which hands a signed-in browser's one-use login code to
//! the `flare` command's loopback listener, `POST /api/tokens/exchange`,
//! which trades the code for a bearer token, and the token routes under
//! `/api/` that share a file, grant it, list and open shares, read the
//! responses to flares since a cursor and revoke a token. A request
//! for an `/api/` path proves its caller with one `Authorization: Bearer`
//! header, and then no cookie is read. The routes that the site's own pages
//! call, such as the comment, grant and Inbox routes, also take the session
//! cookie of a request that has no Authorization header, when its headers
//! show that a page of this site sent it, as `hosted.rs` checks. Without
//! [`Sharing`] these routes and the Inbox answer 404. The lifecycle of login
//! codes and tokens is in `docs/tokens.md`.
//!
//! # Metrics
//!
//! [`App::with_metrics`] with [`Metrics::new`]`(true)` writes one
//! CloudWatch Embedded Metric Format line for each request, created share,
//! sign-in, refused sign-in, token exchange and refused token, through
//! `tracing` with the target [`METRICS_TARGET`]. Metrics are off by
//! default. No route serves the counts, and no line names a person, a
//! token, a session or a share. [`Totals`] counts such lines in a log.
//! `docs/metrics.md` lists every metric and dimension.
//!
//! Every reply, refusals included, carries the threat model's
//! Content-Security-Policy, `Strict-Transport-Security` and seven other
//! headers (`reply.rs`).
//!
//! # Lifecycle
//!
//! This is the landed copy of the lifecycle records. Pending sign-ins and
//! OpenID Connect sessions follow flare-auth-oidc's table.
//!
//! The server process (`flare serve`):
//!
//! | State | Entered by | Left by |
//! | --- | --- | --- |
//! | checking | the command starting | the config, the secret file and provider discovery or the proxy's key set passing, then the stores and the teams; or a coded failure and exit, with nothing bound |
//! | bound | [`Listeners::bind_hosted`] on the configured address | serving starting; or a failure, which closes the listener and exits |
//! | serving | the accept loop starting; no file is written | Ctrl-C or SIGTERM; a listener error |
//! | draining | either of the above | every request in work finishing; or [`Limits::drain`] passing, which drops the requests still in work |
//! | stopped | draining ending, then the abort of a running usage count, which `serve` waits for | final; the sessions and the sealing key stay in DynamoDB, so they outlive the process |
//! | killed | SIGKILL, a crash, a host restart | final; nothing on disk to repair, and the next start keeps the sessions and the sealing key in DynamoDB, so every reader stays signed in |
//!
//! A hosted session (one browser):
//!
//! | State | Entered by | Left by |
//! | --- | --- | --- |
//! | signed in | `complete` succeeding, which removes the session of the browser's current cookie, if any, in the same step that creates the new one; the callback sets `__Host-flare_session` (Lax, Max-Age = the 7-day cap on a session, because a session slides and the server decides when it ends) and answers 303 to the return path | its expiry, 12 hours after the last request that extended it and at most 7 days after sign-in; a restart when the sessions are in memory; a newer successful sign-in in the same browser; the same principal's 9th sign-in anywhere, which ends its earliest-expiring session. Removal from the admit list does not end it |
//! | refused | a kept value that does not open, is expired or has another state; a provider refusal; a full session table | final; no cookie set; any older session of the browser stays live |
//!
//! The kept-state cookie, `__Host-flare_oidc_state`, holds the sealed
//! pending sign-in:
//!
//! | State | Entered by | Left by |
//! | --- | --- | --- |
//! | set | `/auth/oidc/start` | `/auth/oidc/callback`, which clears it on every answer; 600 seconds passing |
//! | cleared | either of the above | final |
//!
//! A callback's place in the callback budget (memory, at most
//! [`Limits::token_calls`] holding and [`Limits::token_waiters`] waiting):
//!
//! | State | Entered by | Left by |
//! | --- | --- | --- |
//! | waiting | `/auth/oidc/callback` arriving while every slot is taken and fewer than `token_waiters` callbacks wait | a slot freeing, which goes to the callback that has waited longest; [`Limits::token_wait`] passing |
//! | holding | a free slot on arrival or while waiting, then an in-work slot | the reply, which frees both |
//! | refused | the queue already full, the wait passing, or no in-work slot | final; 503 `server::busy`, with no token request sent |
//!
//! # Crash points
//!
//! 1. Death between `start` and the callback voids the sealed value with
//!    the key; the callback answers `oidc::refused` and clears the kept
//!    cookie.
//! 2. Death between `complete` and the reply leaves the browser with its
//!    old cookie, which no longer authenticates, and the person signs in
//!    again. `complete` removes the old session and creates the new one
//!    under one lock.
//! 3. A panic in a request's task is caught by the task owner, answered
//!    with 500 `server::fault` and logged with the request ID.
//! 4. Draining that passes [`Limits::drain`] with a request in work aborts
//!    the task, which drops the request, and `serve` returns after the task
//!    has ended.
//!
//! # Invariants
//!
//! 1. No GET route writes a share, a grant or a response.
//! 2. `__Host-flare_session` is set only by `/auth/oidc/callback`, only
//!    after `complete` succeeds with a sealed kept value from the same
//!    browser, and its secret is minted by `complete`, never read from the
//!    request.
//! 3. Nothing stores a principal or a decision between requests.
//! 4. Only `tasks.rs` spawns a task, and every task it spawns ends before
//!    [`Listeners::serve`] returns.
//! 5. No secret reaches the log, a command's output, an error body or a
//!    `Debug` output.
//! 6. Every reply carries the policy and the seven other headers.
//! 7. The site serves only requests whose one Host header is its origin's
//!    authority, and reads no forwarded header or peer address.
//! 8. The site sets only `__Host-` cookies, each with `Secure`, `HttpOnly`
//!    and `Path=/`, and clears them with the same attributes.
//! 9. The site writes no file and stores nothing server-side for an
//!    anonymous request. Its routes with another method than GET are
//!    `/flare/appearance`, `/s/<id>/access` and those under `/api/`.
//!    Under `/api/` the exchange takes a login code, and each other one
//!    takes a bearer token. The comment, grant, seen and recipient routes
//!    also take the session cookie, with the site's exact Origin,
//!    `Sec-Fetch-Site: same-origin` and a JSON `Content-Type`.
//! 10. At most [`Limits::token_calls`] callbacks are in work at once. The
//!     next waits for a slot, in arrival order, for up to
//!     [`Limits::token_wait`], and at most [`Limits::token_waiters`] wait
//!     at once. A waiting callback holds no in-work slot. A callback that
//!     finds the queue full, or whose wait runs out, answers 503
//!     `server::busy` before it takes an in-work slot.
//! 11. A site that `flare serve` starts keeps its sessions and its sealing
//!     key in DynamoDB, so they outlive the process and a restart keeps
//!     every reader signed in. An embedder's site that passes no stores
//!     keeps them in its process's memory; it runs as one process, because
//!     a second process behind the same origin refuses the first one's
//!     kept values and sessions.
//! 12. The server never stores a raw token or login code, and never logs
//!     one: the token store keeps SHA-256 digests, and a token's text
//!     leaves the process only in the exchange's answer.
//! 13. Every event that a request's work logs is inside the request's
//!     span, which holds its id, and each store call ends by the
//!     request's deadline. `/ready` and `/up` need no sign-in; `/ready`
//!     checks the stores at most once every 5 seconds on each server.
#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "BASE-5: test code"))]

mod app;
mod appearance;
mod assets;
mod auth;
mod brand;
mod checks;
mod content;
mod cookies;
mod dates;
mod docs;
mod frame;
mod handlers;
mod header;
mod hosted;
mod images;
mod limits;
mod listen;
mod login_page;
mod metrics;
mod problem;
mod reading;
mod ready;
mod reply;
mod return_path;
mod routes;
mod secret;
mod sharing;
mod sign_in;
mod site;
mod tasks;
mod usage;

pub use app::App;
pub use auth::Admitted;
pub use brand::{
    Accent, Brand, BrandLink, BrandName, LinkRefusal, Logo, LogoRefusal, MAX_LINKS, MAX_LOGO_BYTES,
    NotAccent, NotBrandName, TooManyLinks,
};
pub use content::ContentHost;
pub use crumbkit_clock::{Clock, SystemClock};
pub use limits::Limits;
pub use listen::{BindError, Listeners, ServeError, Stopped};
pub use metrics::{METRICS_TARGET, Metrics, Totals};
pub use sharing::{
    BodyRefused, CheckedHtml, GetFlare, NoAccessRequests, NoFiles, NoSeen, NotGetFlare, Sharing,
    check_html, check_html_share, check_html_version, check_share, check_version,
};
pub use sign_in::{HostedRefusal, HostedSignIn, Unsigned};
pub use site::{OriginError, PublicOrigin, Site};
pub use usage::{
    DEADLINE as USAGE_DEADLINE, MAX_ADMINS, RECOUNT as USAGE_RECOUNT, UsagePage, UsageReaders,
};
