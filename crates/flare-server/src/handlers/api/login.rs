//! `/cli/login`, where a signed-in person lets the `flare` command on their
//! computer sign in.
//!
//! `GET /cli/login?port=<n>&state=<s>&code=<c>` draws the confirmation page
//! and issues no login code. `code` is the code that `flare login` printed,
//! which the page shows so the person can compare the two. A browser with
//! no session is sent to sign in and comes back to the same link, or,
//! behind a proxy, is sent to the proxy's sign-in address. A person whom
//! the share API's admit rule does not admit gets the refusal page with a
//! line that names their account and says how to stop the command.
//!
//! `POST /cli/login` is the page's form. `hosted::check` admits it only with
//! the site's exact Origin and `Sec-Fetch-Site: same-origin`, so a page on
//! another site cannot post it. The form carries a token sealed under the
//! site's sealing keys, which `login_page.rs` describes. It names the
//! session that drew the page and the command's port, state and code, so
//! any instance of the site can answer the post, and the port, state and
//! code of the answer come only from it. A token older than 5 minutes, one
//! that another session drew, or one that this instance already took gets
//! the expired page. Allow then issues a login code and sends
//! the browser to the command's listener with it. Cancel sends the browser
//! to the listener with `cancelled=1` and no code, so the command stops at
//! once.

mod page;

pub(crate) use page::CLI_LOGIN_CSS;

use super::super::Ctx;
use super::super::ctx::Admission;
use crate::assets;
use crate::auth::Admitted;
use crate::handlers::access::reader;
use crate::handlers::edit::{Senders, read_body};
use crate::login_page::{LoginPage, PageFailure};
use crate::problem::{Code, Help, Problem};
use crate::reply::Reply;
use crate::schemas::Schemas;
use crate::secret::{self, Digest};
use crate::sharing::{Api, LoginRedirect, Refusal};
use crate::sign_in::{HostedRefusal, HostedSignIn, Unsigned};
use flare_auth_oidc::Clock as OidcClock;
use flare_contract::ApiCode;
use flare_core::{Credential, PageStore, RecordStore, TOKEN_LIFE, Timestamp};
use flare_render::FormToken;
use http::StatusCode;
use hyper::body::Incoming;
use page::Confirm;
use secrecy::ExposeSecret as _;

/// The shortest and longest state that `flare login` sends.
const STATE_CHARS: std::ops::RangeInclusive<usize> = 16..=128;

/// The characters of the code that `flare login` prints: letters and
/// digits with no 0, O, 1, I or L, so no two look alike.
const CODE_ALPHABET: &[u8] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";

/// The seconds in a day.
const DAY: u64 = 24 * 60 * 60;

/// The `/cli/login` link's port, state and code.
struct Link {
    port: u16,
    state: String,
    code: String,
}

impl Link {
    /// The link in the request's query, or `None` when a part is missing
    /// or malformed.
    fn of<P, R, S, K, H>(ctx: &Ctx<'_, P, R, S, K, H>) -> Option<Self>
    where
        P: PageStore,
        R: RecordStore,
        S: Schemas,
        K: OidcClock,
        H: HostedSignIn<K>,
    {
        let port = ctx
            .query("port")
            .and_then(|text| text.parse::<u16>().ok())
            .filter(|port| *port != 0)?;
        let state = ctx.query("state").filter(|state| {
            STATE_CHARS.contains(&state.len())
                && state
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        })?;
        let code = ctx.query("code").filter(|code| is_code(code))?;
        Some(Self { port, state, code })
    }

    /// The link's path and query, which the sign-in returns to.
    fn path(&self) -> String {
        format!(
            "/cli/login?port={}&state={}&code={}",
            self.port, self.state, self.code
        )
    }
}

/// Whether `code` is two groups of 4 characters of [`CODE_ALPHABET`] with
/// a `-` between them.
fn is_code(code: &str) -> bool {
    let bytes = code.as_bytes();
    bytes.len() == 9
        && bytes.iter().enumerate().all(|(at, byte)| {
            if at == 4 {
                *byte == b'-'
            } else {
                CODE_ALPHABET.contains(byte)
            }
        })
}

/// Who the browser is.
enum Browser {
    /// An admitted person, and their session's digest.
    Person(Admitted, Digest),
    /// Someone the sign-in or the admit rule refuses, with the refusal.
    Refused(Problem),
    /// No one is signed in.
    Unsigned,
}

/// Who the browser that carries `credential` is.
async fn browser<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    credential: Option<&Credential>,
) -> Browser
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let Some(credential @ Credential::Session(_)) = credential else {
        return Browser::Unsigned;
    };
    let admitted = match ctx.admission(credential).await {
        Ok(Admission::Admitted(admitted)) => admitted,
        Ok(Admission::NotAdmitted(refused)) => {
            let sign_out = ctx
                .shared
                .site
                .hosted_sign_in()
                .and_then(HostedSignIn::sign_out);
            let help = Help::CliNotAdmitted {
                account: reader(&refused),
                sign_out: sign_out.map(str::to_owned),
            };
            return Browser::Refused(Problem::with_help(Code::NotAdmitted, help));
        }
        // A cookie that names no one goes to sign in. Any other refusal
        // gets the answer a page gets, so the person sees why and is not
        // sent round to the sign-in again.
        Err(HostedRefusal::SignInNeeded) => return Browser::Unsigned,
        Err(refusal) => return Browser::Refused(ctx.refused(refusal)),
    };
    // The share API's admit rule refuses a principal with no person with
    // the not-admitted page above, so a principal here names a person.
    match secret::session_digest(credential) {
        Some(session) => Browser::Person(admitted, session),
        None => Browser::Unsigned,
    }
}

/// The menus entry script, and whether a page that loads it must say so in
/// its policy.
fn scripted(reply: Reply, menus: Option<&str>) -> Reply {
    if menus.is_some() {
        reply.with_scripts()
    } else {
        reply
    }
}

/// `GET /cli/login`: the confirmation page, which issues no login code.
pub(super) async fn cli_login<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    credential: Option<&Credential>,
    now: Timestamp,
) -> Result<Reply, Refusal>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let link = Link::of(ctx).ok_or(ApiCode::BadQuery)?;
    let (admitted, session) = match browser(ctx, credential).await {
        Browser::Person(admitted, session) => (admitted, session),
        Browser::Refused(problem) => return Ok(problem.reply(ctx.headers, &ctx.shared.brand)),
        Browser::Unsigned => return sign_in_first(ctx, &link),
    };
    let tied = LoginPage {
        session,
        port: link.port,
        state: link.state.clone(),
        code: link.code.clone(),
    };
    let sealed = match &ctx.shared.login_pages {
        Some(pages) => pages.seal(&tied, now.as_secs()).await.ok(),
        None => None,
    };
    let Some(sealed) = sealed else {
        return Ok(Problem::from(Code::FormsUnavailable).reply(ctx.headers, &ctx.shared.brand));
    };
    let token = FormToken::new(sealed);
    let sign_out = ctx
        .shared
        .site
        .hosted_sign_in()
        .and_then(HostedSignIn::sign_out);
    let account = reader(&admitted);
    let back = ctx.back();
    let token_input = secret::hidden_token(&token);
    let page = Confirm {
        account: &account,
        sign_out,
        code: &link.code,
        days: TOKEN_LIFE / DAY,
        expires: now.as_secs().saturating_add(TOKEN_LIFE),
        token_input: &token_input,
        back: &back,
    };
    let menus = assets::menus_entry();
    let html = page::confirm(&ctx.look(), &page, menus);
    Ok(scripted(Reply::html(StatusCode::OK, html), menus).with_form_to_loopback(link.port))
}

/// The answer to a browser with no session: the sign-in, which returns to
/// the same link.
fn sign_in_first<P, R, S, K, H>(ctx: &Ctx<'_, P, R, S, K, H>, link: &Link) -> Result<Reply, Refusal>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    // A sign-in that is not flare's own sends the browser to its own
    // address, which the proxy in front of the site serves.
    if let Some(Unsigned::SignInAt(at)) =
        ctx.shared.site.hosted_sign_in().map(HostedSignIn::unsigned)
    {
        let at = at.ok_or(ApiCode::SignInNeeded)?;
        return Ok(Reply::see_other(at.to_owned()));
    }
    let encoded: String = form_urlencoded::byte_serialize(link.path().as_bytes()).collect();
    Ok(Reply::see_other(format!(
        "/auth/oidc/start?return_to={encoded}"
    )))
}

/// What the confirmation page's post asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    Allow,
    Cancel,
}

/// The post's token and answer. A post with no token answers the expired
/// page, as one with a spent token does.
fn posted(bytes: &[u8]) -> Result<(Option<FormToken>, Answer), Problem> {
    let (mut token, mut answer) = (Vec::new(), Vec::new());
    for (key, value) in form_urlencoded::parse(bytes) {
        match key.as_ref() {
            "token" => token.push(value.into_owned()),
            "answer" => answer.push(value.into_owned()),
            _ => return Err(Code::BadPost.into()),
        }
    }
    let answer = match answer.as_slice() {
        [one] if one == "allow" => Answer::Allow,
        [one] if one == "cancel" => Answer::Cancel,
        _ => return Err(Code::BadPost.into()),
    };
    let token = match token.as_slice() {
        [] => None,
        [one] => Some(FormToken::new(one.clone())),
        _ => return Err(Code::BadPost.into()),
    };
    Ok((token, answer))
}

/// `POST /cli/login`: the confirmation page's Allow or Cancel.
pub(super) async fn cli_answer<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    api: &dyn Api,
    credential: Option<&Credential>,
    body: Incoming,
    now: Timestamp,
) -> Result<Reply, Problem>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let (admitted, session) = match browser(ctx, credential).await {
        Browser::Person(admitted, session) => (admitted, session),
        Browser::Refused(problem) => return Err(problem),
        Browser::Unsigned => return Err(ctx.sign_in_needed()),
    };
    let bytes = read_body(ctx, body, Senders::SignedIn).await?;
    let (token, answer) = posted(&bytes)?;
    let pages = ctx
        .shared
        .login_pages
        .as_ref()
        .ok_or(Code::FormsUnavailable)?;
    let page = match token {
        Some(token) => match pages.take(token.expose_secret(), now.as_secs()).await {
            Ok(page) => Some(page),
            Err(PageFailure::Spent) => None,
            Err(PageFailure::Unavailable) => return Err(Code::FormsUnavailable.into()),
        },
        None => None,
    };
    let Some(page) = page.filter(|page| secret::same(&page.session, &session)) else {
        let menus = assets::menus_entry();
        let html = page::expired(&ctx.look(), &reader(&admitted), menus);
        return Ok(scripted(Reply::html(StatusCode::GONE, html), menus));
    };
    match answer {
        Answer::Allow => {
            // A store that cannot issue the code answers the problem
            // document that this route has always answered.
            let code = match api.issue_code(&admitted.principal, page.port, now).await {
                Ok(code) => code,
                Err(code) => {
                    let origin = ctx
                        .shared
                        .site
                        .origin()
                        .map_or("", |origin| origin.as_str());
                    return Ok(super::refused(code.into(), origin));
                }
            };
            Ok(Reply::see_other(
                LoginRedirect::new(page.port, page.state, code).location(),
            ))
        }
        Answer::Cancel => Ok(Reply::see_other(format!(
            "http://127.0.0.1:{}/callback?state={}&cancelled=1",
            page.port, page.state
        ))),
    }
}
