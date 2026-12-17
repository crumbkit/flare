//! [`Branding`]: the brand as the server uses it, with its stylesheet,
//! the stylesheet's address, the logo files' names and the home path that
//! the brand mark links to.

use super::colour::{self, Oklch};
use super::{Brand, BrandLink, BrandName, Logo};
use crate::docs;
use crate::site::SiteKind;
use aws_lc_rs::digest::{SHA256, digest};

/// A logo as the server serves it: its file name and the file.
type Served = (String, Logo);

/// The brand as the server uses it.
#[derive(Debug)]
pub(crate) struct Branding {
    brand: Brand,
    stylesheet: String,
    href: String,
    logo: Option<Served>,
    logo_dark: Option<Served>,
    home: &'static str,
}

impl Default for Branding {
    fn default() -> Self {
        Self::new(Brand::default())
    }
}

/// The first 16 hex digits of the SHA-256 of `bytes`.
fn short_hash(bytes: &[u8]) -> String {
    digest(&SHA256, bytes)
        .as_ref()
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

impl Branding {
    /// The brand's stylesheet, address and logo names.
    pub(crate) fn new(brand: Brand) -> Self {
        let served = |logo: &Logo| {
            let name = format!(
                "brand-logo-{}.{}",
                short_hash(logo.bytes()),
                logo.extension()
            );
            (name, logo.clone())
        };
        let logo = brand.logo.as_ref().map(served);
        let logo_dark = brand.logo_dark.as_ref().map(served);
        let rules = rules(&brand);
        let base = docs::stylesheet();
        let (stylesheet, href) = if rules.is_empty() {
            (base, String::from("/flare/style.css"))
        } else {
            let href = format!("/flare/style.css?brand={}", short_hash(rules.as_bytes()));
            (format!("{base}{rules}"), href)
        };
        Self {
            brand,
            stylesheet,
            href,
            logo,
            logo_dark,
            home: SiteKind::Local.home(),
        }
    }

    /// The same branding with the brand mark linking to the home of `site`.
    #[must_use]
    pub(crate) const fn for_site(mut self, site: SiteKind) -> Self {
        self.home = site.home();
        self
    }

    /// The path the brand mark links to: the site's home.
    pub(crate) const fn home(&self) -> &'static str {
        self.home
    }

    /// The name each page gives the site: the brand's, or "flare".
    pub(crate) fn name(&self) -> &str {
        self.brand.name.as_ref().map_or("flare", BrandName::as_str)
    }

    /// The whole stylesheet, the brand's rules last.
    pub(crate) fn stylesheet(&self) -> &str {
        &self.stylesheet
    }

    /// The stylesheet's address, which changes with the brand's rules.
    pub(crate) fn href(&self) -> &str {
        &self.href
    }

    /// The header links.
    pub(crate) fn links(&self) -> &[BrandLink] {
        &self.brand.links
    }

    /// The logo's file name, and the dark logo's when there is one.
    pub(crate) fn logo_names(&self) -> (Option<&str>, Option<&str>) {
        (
            self.logo.as_ref().map(|(name, _)| name.as_str()),
            self.logo_dark.as_ref().map(|(name, _)| name.as_str()),
        )
    }

    /// Each logo the server serves, with its file name.
    pub(crate) fn logos(&self) -> impl Iterator<Item = (&str, &Logo)> {
        self.logo
            .iter()
            .chain(&self.logo_dark)
            .map(|(name, logo)| (name.as_str(), logo))
    }

    /// The logo served as `name`.
    pub(crate) fn logo(&self, name: &str) -> Option<&Logo> {
        self.logos()
            .find(|(served, _)| *served == name)
            .map(|(_, logo)| logo)
    }
}

/// The selectors of the dark theme: a dark system unless the reader chose
/// light, then the reader's choice of dark.
const DARK_SYSTEM: &str = "@media (prefers-color-scheme: dark) { :root:not([data-theme=\"light\"])";
const DARK_CHOSEN: &str = ":root[data-theme=\"dark\"]";

/// The brand's rules, appended to the stylesheet: the accent tokens of
/// each theme, and the swap of the two logos in the dark theme. Empty for
/// a brand that changes neither.
fn rules(brand: &Brand) -> String {
    let mut rules = String::new();
    if let Some(accent) = brand.accent {
        let (r, g, b) = accent.rgb;
        let tokens = colour::tokens(Oklch::from_hex(r, g, b));
        let set = |theme: colour::Theme| {
            format!(
                "--accent: {}; --accent-tint: {}; --accent-ink: {}; --unread: var(--accent);",
                theme.accent.css(),
                theme.tint.css(),
                theme.ink.css()
            )
        };
        let (light, dark) = (set(tokens.light), set(tokens.dark));
        rules.push_str(&format!(
            "\n/* The deployment's accent */\n:root {{ {light} }}\n{DARK_SYSTEM} {{ {dark} }} }}\n{DARK_CHOSEN} {{ {dark} }}\n"
        ));
    }
    if brand.logo.is_some() && brand.logo_dark.is_some() {
        rules.push_str(&format!(
            "\n/* The deployment's dark logo */\n.brand .logo-dark {{ display: none; }}\n{DARK_SYSTEM} .brand .logo-light {{ display: none; }} :root:not([data-theme=\"light\"]) .brand .logo-dark {{ display: inline; }} }}\n{DARK_CHOSEN} .brand .logo-light {{ display: none; }}\n{DARK_CHOSEN} .brand .logo-dark {{ display: inline; }}\n"
        ));
    }
    rules
}
