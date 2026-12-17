//! The reader's appearance: System, Light or Dark, kept in the cookie
//! `__Host-flare_appearance`, and [`Look`], which every flare page is drawn with.
//!
//! `POST /flare/appearance`, on the hosted site, takes a form with
//! `appearance`, one of `system`, `light` and `dark`, and `back`, the page
//! to return to. It sets the cookie to `light` or `dark` for a year, or
//! clears it for System, and answers 303 to `back`, or to the site's home
//! when `back` is not a local path of at most 2,048 bytes: `/` on the hosted
//! site and `/flare/` on the local site. The cookie is not
//! signed: it holds only a display choice, and any value but `light` or
//! `dark` is ignored, so the page follows the system. Like every cookie the
//! hosted site sets, it is a `__Host-` cookie, bound to the site's exact
//! host, `Secure` and `Path=/`; it is also `HttpOnly` and `SameSite=Lax`.
//! The server keeps nothing per reader. The local site has no header with
//! the reader's initials, so it offers no menu and serves no route.
//!
//! Every page marks its root `data-theme="light"` or `"dark"` from the
//! cookie, and leaves it unmarked for System; flare-render's stylesheet
//! picks the tokens from that mark and the system setting.

use crate::brand::Branding;
use crate::cookies::{Cookie, cookie};
use crate::docs::escape;
use crate::handlers::Ctx;
use crate::handlers::Senders;
use crate::problem::{Code, Problem};
use crate::reply::Reply;
use crate::schemas::Schemas;
use crate::sign_in::HostedSignIn;
use crate::site::SiteKind;
use flare_auth_oidc::Clock as OidcClock;
use flare_core::{PageStore, RecordStore};
use http::HeaderMap;
use hyper::body::Incoming;

/// The cookie's name.
pub(crate) const COOKIE: &str = "__Host-flare_appearance";

/// The longest return path, in bytes.
const MAX_BACK: usize = 2048;

/// The largest form body: the return path, encoded, and the choice.
const MAX_BODY: usize = 3 * MAX_BACK + 64;

/// How long the cookie lasts: a year, in seconds.
const YEAR: u32 = 365 * 24 * 60 * 60;

/// The theme a page is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Theme {
    /// The system's setting: no cookie, or one with another value.
    System,
    /// The light theme, chosen.
    Light,
    /// The dark theme, chosen.
    Dark,
}

impl Theme {
    /// The theme the request's one `__Host-flare_appearance` cookie chooses.
    pub(crate) fn of(headers: &HeaderMap) -> Self {
        match cookie(headers, COOKIE) {
            Cookie::One("light") => Self::Light,
            Cookie::One("dark") => Self::Dark,
            _ => Self::System,
        }
    }

    /// The page's opening `<html>` tag, marked with a chosen theme.
    pub(crate) fn html(self) -> &'static str {
        match self {
            Self::System => "<html lang=\"en\">",
            Self::Light => "<html lang=\"en\" data-theme=\"light\">",
            Self::Dark => "<html lang=\"en\" data-theme=\"dark\">",
        }
    }
}

/// What a page is drawn with: the deployment's brand and the reader's
/// theme.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Look<'a> {
    /// The brand.
    pub(crate) brand: &'a Branding,
    /// The theme.
    pub(crate) theme: Theme,
}

impl<'a> Look<'a> {
    /// The look of a page answering a request with `headers`.
    pub(crate) fn new(brand: &'a Branding, headers: &HeaderMap) -> Self {
        Self {
            brand,
            theme: Theme::of(headers),
        }
    }

    /// The page's title element, `title` followed by the site's name, and
    /// the stylesheet's link.
    pub(crate) fn head(&self, title: &str) -> String {
        self.head_between(title, " - ")
    }

    /// [`Look::head`] with `between` in place of the hyphen that separates
    /// the title from the site's name.
    pub(crate) fn head_between(&self, title: &str, between: &str) -> String {
        format!(
            "<title>{}{between}{}</title>\n<link rel=\"stylesheet\" href=\"{}\">\n",
            escape(title),
            escape(self.brand.name()),
            escape(self.brand.href())
        )
    }
}

/// The look of an unbranded page in the system's theme, for tests.
#[cfg(test)]
pub(crate) fn plain() -> Look<'static> {
    static PLAIN: std::sync::LazyLock<Branding> = std::sync::LazyLock::new(Branding::default);
    Look {
        brand: &PLAIN,
        theme: Theme::System,
    }
}

/// The reader's choice in the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Choice {
    /// Follow the system: clear the cookie.
    System,
    /// Light.
    Light,
    /// Dark.
    Dark,
}

/// The `Set-Cookie` value for `choice`.
pub(crate) fn set_cookie(choice: Choice) -> String {
    let (value, age) = match choice {
        Choice::System => ("", 0),
        Choice::Light => ("light", YEAR),
        Choice::Dark => ("dark", YEAR),
    };
    format!("{COOKIE}={value}; Path=/; Max-Age={age}; SameSite=Lax; HttpOnly; Secure")
}

/// `path` when it is a local path of at most 2,048 bytes, and the home of
/// `site` otherwise. A local path starts with one `/`, is not `//` or `/\`,
/// which browsers read as another host, and holds no control character.
pub(crate) fn back(path: &str, site: SiteKind) -> &str {
    let local = path.len() <= MAX_BACK
        && path.starts_with('/')
        && !path.starts_with("//")
        && !path.starts_with("/\\")
        && !path.chars().any(char::is_control);
    if local { path } else { site.home() }
}

/// The choice and the return path in a form body: exactly one
/// `appearance` of the three values, and at most one `back`. Without a
/// `back`, the return path is the home of `site`.
pub(crate) fn choice(body: &[u8], site: SiteKind) -> Result<(Choice, String), Code> {
    let mut appearance = None;
    let mut path = None;
    for (key, value) in form_urlencoded::parse(body) {
        let slot = match key.as_ref() {
            "appearance" => &mut appearance,
            "back" => &mut path,
            _ => continue,
        };
        if slot.replace(value.into_owned()).is_some() {
            return Err(Code::BadQuery);
        }
    }
    let choice = match appearance.as_deref() {
        Some("system") => Choice::System,
        Some("light") => Choice::Light,
        Some("dark") => Choice::Dark,
        _ => return Err(Code::BadQuery),
    };
    let path = path
        .as_deref()
        .map_or(site.home(), |path| back(path, site))
        .to_owned();
    Ok((choice, path))
}

/// `POST /flare/appearance`: sets or clears the cookie and returns to the
/// page the form names.
pub(crate) async fn post<P, R, S, K, H>(
    ctx: &Ctx<'_, P, R, S, K, H>,
    body: Incoming,
) -> Result<Reply, Problem>
where
    P: PageStore,
    R: RecordStore,
    S: Schemas,
    K: OidcClock,
    H: HostedSignIn<K>,
{
    let limit = (MAX_BODY, Code::BodyTooLarge);
    let bytes = crate::handlers::read_limited(ctx, body, limit, Senders::Anyone).await?;
    let (choice, path) = choice(&bytes, ctx.shared.site.kind())?;
    Ok(Reply::see_other(path).cookie(set_cookie(choice)))
}

#[cfg(test)]
mod tests;
