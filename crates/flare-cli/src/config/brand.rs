//! `hosted.brand`: the deployment's name, logos, header links and accent
//! colour, which every flare page shows. Every key is optional, a null
//! counts as absent, and without the section the pages are flare's own.
//!
//! - `name`: 1 to 40 characters with no control character.
//! - `logo` and `logo_dark`: absolute paths of PNG, WebP or SVG files of at
//!   most 64 KiB each, read once here when `flare serve` starts and held in
//!   memory. `logo_dark` needs `logo`.
//! - `accent`: `#` and six hex digits.
//! - `links`: at most 6 objects of `label` (1 to 24 characters), `href`
//!   (an https URL with a host and no user name or password) and an
//!   optional `new_tab`.
//!
//! serde reads the shape, so the section and each link refuse unknown keys
//! and a list in place of an object, with config/shape.rs's wording. The
//! checks of each value here are [`BrandRefusal`]s, which name the key,
//! such as `hosted.brand.links[2].href`, and never repeat the value.

use flare_server::{
    Accent, Brand, BrandLink, BrandName, LinkRefusal, Logo, LogoRefusal, MAX_LINKS, MAX_LOGO_BYTES,
    NotAccent, NotBrandName,
};
use serde::de::{self, Deserialize, Deserializer, MapAccess, Visitor};
use std::fmt;
use std::marker::PhantomData;
use std::path::Path;

/// The section as the file gives it.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Fields {
    name: Option<String>,
    logo: Option<String>,
    logo_dark: Option<String>,
    accent: Option<String>,
    links: Option<Vec<Object<LinkFields>>>,
}

/// A link as the file gives it.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct LinkFields {
    label: String,
    href: String,
    new_tab: Option<bool>,
}

/// `T`, read only from a JSON object. A derived struct also reads a list
/// by position, which a brand and its links refuse.
struct Object<T>(T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        /// Visits a map, and refuses anything else as not a map.
        struct Only<T>(PhantomData<T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for Only<T> {
            type Value = Object<T>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a map")
            }

            fn visit_map<M: MapAccess<'de>>(self, map: M) -> Result<Object<T>, M::Error> {
                T::deserialize(de::value::MapAccessDeserializer::new(map)).map(Object)
            }
        }

        deserializer.deserialize_map(Only(PhantomData))
    }
}

/// The `hosted.brand` section as the file gives it.
pub(super) struct BrandSection(Fields);

impl<'de> Deserialize<'de> for BrandSection {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Object::<Fields>::deserialize(deserializer).map(|Object(fields)| Self(fields))
    }
}

/// Which logo a refusal is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LogoKey {
    /// `hosted.brand.logo`, the logo of the light theme.
    Light,
    /// `hosted.brand.logo_dark`.
    Dark,
}

impl fmt::Display for LogoKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Light => "hosted.brand.logo",
            Self::Dark => "hosted.brand.logo_dark",
        })
    }
}

/// A value of `hosted.brand` that its type refuses.
#[derive(Debug, thiserror::Error)]
pub(crate) enum BrandRefusal {
    /// `hosted.brand.name` is not a brand name.
    #[error("hosted.brand.name is refused: {0}")]
    Name(NotBrandName),
    /// `hosted.brand.accent` is not a colour.
    #[error("hosted.brand.accent is refused: {0}")]
    Accent(NotAccent),
    /// A logo's path is not absolute.
    #[error("{0} must be an absolute path")]
    LogoNotAbsolute(LogoKey),
    /// A logo's file could not be read.
    #[error("{key} could not be read: {error}")]
    LogoUnreadable {
        /// Which logo.
        key: LogoKey,
        /// Why.
        error: std::io::Error,
    },
    /// A logo's file is not a logo.
    #[error("{key} is refused: {refusal}")]
    Logo {
        /// Which logo.
        key: LogoKey,
        /// Why.
        refusal: LogoRefusal,
    },
    /// `hosted.brand.logo_dark` without `hosted.brand.logo`.
    #[error("hosted.brand.logo_dark needs hosted.brand.logo, the logo of the light theme")]
    DarkWithoutLight,
    /// More links than a brand holds.
    #[error("hosted.brand.links holds {count} links; a brand holds at most {MAX_LINKS}")]
    TooManyLinks {
        /// How many links the file gives.
        count: usize,
    },
    /// A link's label or address is refused.
    #[error(
        "hosted.brand.links[{at}].{} is refused: {refusal}",
        match refusal { LinkRefusal::Label => "label", LinkRefusal::Href => "href" }
    )]
    Link {
        /// The link's index, counted from 0.
        at: usize,
        /// Why.
        refusal: LinkRefusal,
    },
}

/// The logo file at `path`, read once.
fn logo(path: &str, key: LogoKey) -> Result<Logo, BrandRefusal> {
    let path = Path::new(path);
    if !path.is_absolute() {
        return Err(BrandRefusal::LogoNotAbsolute(key));
    }
    let most = u64::try_from(MAX_LOGO_BYTES).unwrap_or(u64::MAX);
    let bytes = crate::bounded::up_to(path, most)
        .map_err(|error| BrandRefusal::LogoUnreadable { key, error })?;
    Logo::try_from(bytes).map_err(|refusal| BrandRefusal::Logo { key, refusal })
}

/// The links of `hosted.brand.links`.
fn links(links: Vec<Object<LinkFields>>) -> Result<Vec<BrandLink>, BrandRefusal> {
    if links.len() > MAX_LINKS {
        return Err(BrandRefusal::TooManyLinks { count: links.len() });
    }
    links
        .into_iter()
        .enumerate()
        .map(|(at, Object(link))| {
            BrandLink::new(&link.label, &link.href, link.new_tab.unwrap_or(false))
                .map_err(|refusal| BrandRefusal::Link { at, refusal })
        })
        .collect()
}

/// The brand that `hosted.brand` gives, or flare's own without it.
///
/// # Errors
///
/// Returns the refusal, naming the key.
pub(crate) fn brand(section: Option<BrandSection>) -> Result<Brand, BrandRefusal> {
    let Some(BrandSection(fields)) = section else {
        return Ok(Brand::default());
    };
    let mut brand = Brand::default();
    if let Some(name) = fields.name {
        brand = brand.with_name(BrandName::try_from(name.as_str()).map_err(BrandRefusal::Name)?);
    }
    if fields.logo_dark.is_some() && fields.logo.is_none() {
        return Err(BrandRefusal::DarkWithoutLight);
    }
    if let Some(path) = fields.logo {
        brand = brand.with_logo(logo(&path, LogoKey::Light)?);
    }
    if let Some(path) = fields.logo_dark {
        brand = brand.with_logo_dark(logo(&path, LogoKey::Dark)?);
    }
    if let Some(accent) = fields.accent {
        brand = brand.with_accent(Accent::try_from(accent.as_str()).map_err(BrandRefusal::Accent)?);
    }
    if let Some(items) = fields.links {
        let count = items.len();
        // links() refuses more than MAX_LINKS first, so with_links accepts
        // what it is given; its refusal is mapped to the same variant.
        brand = brand
            .with_links(links(items)?)
            .map_err(|_| BrandRefusal::TooManyLinks { count })?;
    }
    Ok(brand)
}

#[cfg(test)]
mod tests;
