//! The header of the hosted site's pages (the reading page, the Inbox,
//! Shared by me, the no-access page and the compare page), as artboards 23
//! to 27 of the signed branding mockup draw it: the brand, with the logo
//! 24px high beside the name, then the deployment's site links, then
//! flare's own links, and the reader's initials at the far end.
//!
//! Below 640px the site links move into a Links menu. The initials open a
//! menu that names the reader and offers System, Light and Dark, each a
//! submit button of one form that posts to `/flare/appearance` with the
//! page to return to. Both menus are `<details>` elements, so they open
//! and close without a script. The reading page, the Inbox and Shared by
//! me load the menus entry script when the build embedded it, and that
//! script also closes the open menu on Escape, returning focus to its
//! summary, and when focus leaves it. The no-access page and the compare
//! page load no script, so their menus close only when the reader presses
//! the summary again, and do not close on Escape or when focus leaves them.
//!
//! The initials stay at the top right of the header at every width, and
//! below 640px the Links menu's summary sits at the right end of the
//! brand's line. Each menu opens below its summary with its right edge on
//! the summary's right edge, and is never wider than the screen less the
//! header's padding, so an open menu always lies inside the screen.

use crate::appearance::{Look, Theme};
use crate::brand::Branding;
use crate::docs::escape;
use crate::reading::initials;

/// The rules for the header's brand, site links and menus.
pub(crate) const CSS: &str = r#"
/* The header's brand, site links and menus (branding mockup, artboards 23 to 27) */
.bar { flex-wrap: nowrap; align-items: flex-start; }
.bar > .row { flex: 1 1 auto; min-width: 0; }
.brand { display: inline-flex; align-items: center; gap: 8px; min-width: 0; overflow-wrap: anywhere; }
.brand .logo { height: 24px; width: auto; flex: none; }
body.flare .bar nav.links a { color: var(--muted); }
.bar .ext { color: var(--muted); font-size: 12px; }
.links-menu { display: none; position: relative; }
.links-menu summary { list-style: none; cursor: pointer; padding: 6px 10px; border: 1px solid var(--line); border-radius: var(--radius); background: var(--card); font-size: 13px; display: inline-flex; gap: 6px; align-items: center; }
.links-menu summary::-webkit-details-marker, .appearance summary::-webkit-details-marker { display: none; }
.links-menu summary::after { content: "\25BE"; font-size: 10px; color: var(--muted); }
.links-menu[open] summary { border-color: var(--accent); }
.links-menu .menu { right: 0; }
.appearance { position: relative; flex: none; margin: 2px 0 0 auto; }
.appearance summary.who { list-style: none; cursor: pointer; }
.appearance[open] summary.who { border-color: var(--accent); color: var(--accent-ink); background: var(--accent-tint); }
.appearance .menu { right: 0; }
.bar .menu { position: absolute; top: calc(100% + 6px); z-index: 3; background: var(--card); border: 1px solid var(--line); border-radius: var(--radius); box-shadow: 0 8px 24px oklch(20% .02 240 / .16); padding: 6px; display: flex; flex-direction: column; gap: 2px; min-width: min(220px, 100vw - 32px); max-width: calc(100vw - 32px); }
.bar .menu .lab { font-size: 12px; letter-spacing: normal; text-transform: none; color: var(--muted); padding: 6px 8px 2px; }
.bar .menu .id { font-size: 13px; padding: 0 8px 8px; border-bottom: 1px solid var(--line-soft); margin-bottom: 4px; overflow-wrap: anywhere; }
.bar .menu form { display: contents; }
body.flare .bar .menu :is(button, a) { background: none; border: 0; text-align: left; font: 14px var(--font-body); color: var(--fg); padding: 9px 8px; border-radius: var(--radius); cursor: pointer; display: flex; justify-content: space-between; gap: 8px; text-decoration: none; min-height: 36px; align-items: center; }
body.flare .bar .menu :is(button, a):hover { background: var(--surface-2); }
body.flare .bar .menu button[aria-pressed="true"] { background: var(--accent-tint); color: var(--accent-ink); font-weight: 500; }
.bar :is(summary, .menu button, .menu a):focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
@media (max-width: 640px) {
  .bar nav.links { display: none; }
  .links-menu { display: block; margin-left: auto; }
  .links-menu ~ nav { flex-basis: 100%; }
}
"#;

/// The brand: the logos, when the deployment set them, and the name.
fn brand(brand: &Branding) -> String {
    let (light, dark) = brand.logo_names();
    let image = |class: &str, name: &str| {
        format!(
            "<img class=\"logo {class}\" src=\"/flare/assets/{}\" alt=\"\" height=\"24\">",
            escape(name)
        )
    };
    let logos: String = light
        .map(|name| image("logo-light", name))
        .into_iter()
        .chain(
            dark.filter(|_| light.is_some())
                .map(|name| image("logo-dark", name)),
        )
        .collect();
    format!(
        "<span class=\"brand\">{logos}{}</span>",
        escape(brand.name())
    )
}

/// The site links in a nav, then the same links in the Links menu, or
/// nothing when the deployment set none.
fn links(brand: &Branding) -> String {
    if brand.links().is_empty() {
        return String::new();
    }
    let anchors: String = brand
        .links()
        .iter()
        .map(|link| {
            let (target, mark) = if link.new_tab() {
                (
                    " target=\"_blank\" rel=\"noopener noreferrer\"",
                    "<span class=\"ext\" aria-hidden=\"true\"> \u{2197}</span><span class=\"visually-hidden\">, opens in a new tab</span>",
                )
            } else {
                ("", "")
            };
            format!(
                "<a href=\"{}\"{target}>{}{mark}</a>",
                escape(link.href()),
                escape(link.label())
            )
        })
        .collect();
    format!(
        "<nav class=\"links\" aria-label=\"Site links\">{anchors}</nav><details class=\"links-menu\"><summary>Links</summary><div class=\"menu\">{anchors}</div></details>"
    )
}

/// One choice of the appearance menu, pressed and ticked when it is the
/// page's theme.
fn choice(value: &str, label: &str, pressed: bool) -> String {
    let tick = if pressed {
        " <span aria-hidden=\"true\">\u{2713}</span>"
    } else {
        ""
    };
    format!(
        "<button type=\"submit\" name=\"appearance\" value=\"{value}\" aria-pressed=\"{pressed}\">{label}{tick}</button>"
    )
}

/// The reader's initials and the appearance menu they open.
fn appearance(theme: Theme, reader: &str, back: &str) -> String {
    format!(
        "<details class=\"appearance\"><summary class=\"who\" title=\"{reader}\"><span class=\"visually-hidden\">Signed in as {reader}: </span>{initials}</summary><div class=\"menu\"><div class=\"lab\">Signed in as</div><div class=\"id\">{reader}</div><form method=\"post\" action=\"/flare/appearance\"><input type=\"hidden\" name=\"back\" value=\"{back}\">{system}{light}{dark}</form></div></details>",
        reader = escape(reader),
        initials = escape(&initials(reader)),
        back = escape(back),
        system = choice("system", "System", theme == Theme::System),
        light = choice("light", "Light", theme == Theme::Light),
        dark = choice("dark", "Dark", theme == Theme::Dark),
    )
}

/// The header of a hosted page for `reader`, with flare's links `nav`
/// after the brand and the site links, and an appearance menu that returns
/// to `back`.
pub(crate) fn header(look: &Look<'_>, reader: &str, nav: &str, back: &str) -> String {
    header_with(look, reader, nav, back, "")
}

/// The header of [`header`] with `extra`, such as the reading page's Share
/// placeholder, just before the reader's initials.
pub(crate) fn header_with(
    look: &Look<'_>,
    reader: &str,
    nav: &str,
    back: &str,
    extra: &str,
) -> String {
    format!(
        "<header class=\"bar\"><div class=\"row\">{brand}{links}<nav aria-label=\"Flare\">{nav}</nav></div>{extra}{appearance}</header>\n",
        brand = brand(look.brand),
        links = links(look.brand),
        appearance = appearance(look.theme, reader, back),
    )
}

#[cfg(test)]
mod tests;
