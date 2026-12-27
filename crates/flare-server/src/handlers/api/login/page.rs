//! The pages of `/cli/login`, as the signed confirmation-page mockup draws
//! them: the confirmation page and the page of an expired or used
//! confirmation page. Both use the no-access page's card and the hosted
//! header. Their words are the signed words of 17 December 2026.

use crate::appearance::Look;
use crate::docs::escape;
use crate::handlers::access::{NAV, long_date};
use crate::header::header;
use crate::reading::script_tags;

/// The rules that the confirmation page adds to the no-access page's card,
/// which the server's stylesheet ends with.
pub(crate) const CLI_LOGIN_CSS: &str = r#"
/* The flare command's confirmation page (confirmation-page mockup) */
.gate .facts { display: grid; grid-template-columns: 9.5em minmax(0, 1fr); gap: 10px 14px; margin: 0; border-top: 1px solid var(--line-soft); border-bottom: 1px solid var(--line-soft); padding: 14px 0; }
.gate .facts dt { font-size: 12px; color: var(--muted); padding-top: 1px; }
.gate .facts dd { margin: 0; display: flex; flex-direction: column; gap: 2px; min-width: 0; overflow-wrap: anywhere; }
.gate .facts .sub { font-size: 12px; color: var(--muted); }
.gate code.match { font: 600 22px/1.2 var(--font-mono); letter-spacing: .08em; color: var(--accent-ink); background: var(--accent-tint); border-radius: var(--radius); padding: 6px 10px; align-self: flex-start; }
.gate .muted { color: var(--muted); font-size: 13px; }
.gate .acts { display: flex; gap: 8px; flex-wrap: wrap; align-items: center; }
.gate .ghost { background: var(--card); border: 1px solid var(--line-strong); border-radius: var(--radius); padding: 0 14px; min-height: 36px; font: 14px var(--font-body); color: var(--fg); cursor: pointer; }
.gate .ghost:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
/* WebKit does not count autofocus as focus-visible, so Allow, which the
   page focuses so that Enter allows, draws its ring on any focus. */
.gate .acts .btn[autofocus]:focus { outline: 2px solid var(--accent); outline-offset: 2px; }
.gate .msg.note { background: var(--amber-tint); color: var(--amber-ink); }
@media (max-width: 480px) { .gate .facts { grid-template-columns: minmax(0, 1fr); } }
"#;

/// The separator between a page's title and the site's name in these
/// pages' tab titles, the hyphen of the other hosted pages.
const BETWEEN: &str = " - ";

/// What the confirmation page shows.
pub(super) struct Confirm<'a> {
    /// The signed-in account.
    pub(super) account: &'a str,
    /// The sign-out address, which "Use another account" links to.
    pub(super) sign_out: Option<&'a str>,
    /// The code the command printed.
    pub(super) code: &'a str,
    /// How many days a token lives.
    pub(super) days: u64,
    /// When a token issued now expires, in seconds since 1970.
    pub(super) expires: u64,
    /// The hidden input that carries the form token.
    pub(super) token_input: &'a str,
    /// The request's path and query, which the appearance menu returns to.
    pub(super) back: &'a str,
}

/// The whole document around `main`, titled `title`, with the hosted header
/// for `reader` and the menus entry script `menus` when the build embedded
/// one.
fn document(
    look: &Look<'_>,
    (title, reader, back): (&str, &str, &str),
    main: &str,
    menus: Option<&str>,
) -> String {
    format!(
        "<!DOCTYPE html>\n{html}\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n{head}{script}</head>\n<body class=\"flare access\">\n{header}<main class=\"screen\">\n{main}\n</main>\n</body>\n</html>\n",
        html = look.theme.html(),
        head = look.head_between(title, BETWEEN),
        script = script_tags(&menus.into_iter().collect::<Vec<_>>()),
        header = header(look, reader, NAV, back),
    )
}

/// The confirmation page.
pub(super) fn confirm(look: &Look<'_>, page: &Confirm<'_>, menus: Option<&str>) -> String {
    let other = page.sign_out.map_or_else(String::new, |out| {
        format!(
            "<span class=\"sub\"><a href=\"{}\">Use another account</a></span>",
            escape(out)
        )
    });
    let (until, stamp) = long_date(page.expires);
    let main = format!(
        "<form class=\"gate\" method=\"post\" action=\"/cli/login\">{token}<h1>Sign in the flare command on this computer?</h1><p>A <code>flare login</code> command is asking to use your {brand} account. Press Allow only if you started it on this computer just now and the code below matches the code in your terminal.</p><dl class=\"facts\"><dt>Account</dt><dd><span>{account}</span>{other}</dd><dt>What it can do</dt><dd><span>What you can do on this site, such as sharing flares, reading the flares shared with you, and commenting.</span></dd><dt>For how long</dt><dd><span>{days} days, until <time datetime=\"{stamp}\">{until}</time>.</span><span class=\"sub\"><code>flare logout</code> on this computer ends it sooner.</span></dd><dt>Code</dt><dd><code class=\"match\">{code}</code><span class=\"sub\">Your terminal shows a code too. It must be the same.</span></dd></dl><p class=\"muted\">If you press Allow, <code>flare</code> saves a token on this computer. A token is a secret key that lets <code>flare</code> use your account without opening a browser. Allow works only in a browser on the same computer as the terminal.</p><div class=\"acts\"><button class=\"btn\" type=\"submit\" name=\"answer\" value=\"allow\" autofocus>Allow</button><button class=\"ghost\" type=\"submit\" name=\"answer\" value=\"cancel\">Cancel</button><span class=\"muted\">Cancel stops this sign-in.</span></div></form>",
        token = page.token_input,
        brand = escape(look.brand.name()),
        account = escape(page.account),
        days = page.days,
        stamp = escape(&stamp),
        until = escape(&until),
        code = escape(page.code),
    );
    document(
        look,
        ("Sign in the flare command", page.account, page.back),
        &main,
        menus,
    )
}

/// The page of a confirmation page that expired or was already used.
pub(super) fn expired(look: &Look<'_>, reader: &str, menus: Option<&str>) -> String {
    let main = "<div class=\"gate\"><h1>This sign-in page has expired or was already used</h1><p class=\"msg note\" role=\"status\">This page did not sign in the <code>flare</code> command.</p><p>A sign-in page works once, and only for 5 minutes after it opens. Run <code>flare login</code> again in your terminal to get a new page.</p><p class=\"muted\">If the command already signed in, its terminal says so, and you need do nothing.</p></div>";
    document(
        look,
        ("Sign-in page expired", reader, "/inbox"),
        main,
        menus,
    )
}

#[cfg(test)]
mod tests;
