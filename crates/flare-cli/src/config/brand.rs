//! `hosted.brand`: the deployment's name, logos, header links and accent
//! colour, which every flare page shows. Every key is optional, and
//! without the section the pages are flare's own.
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
//! The section and each link refuse unknown keys. A refusal names the key,
//! such as `hosted.brand.links[2].href`, and never repeats the value, so
//! these keys are read from the JSON values by hand rather than through
//! serde, whose type errors quote the value.

use flare_server::{
    Accent, Brand, BrandLink, BrandName, LinkRefusal, Logo, MAX_LINKS, MAX_LOGO_BYTES,
};
use serde_json::{Map, Value};
use std::io::Read as _;
use std::path::Path;

/// The keys of the section.
const KEYS: [&str; 5] = ["name", "logo", "logo_dark", "accent", "links"];

/// The keys of a link.
const LINK_KEYS: [&str; 3] = ["label", "href", "new_tab"];

/// The object at `key`, refusing a key that is not in `known`.
fn object<'v>(
    value: &'v Value,
    key: &str,
    known: &[&str],
) -> Result<&'v Map<String, Value>, String> {
    let Value::Object(map) = value else {
        return Err(format!("{key} must be an object"));
    };
    if let Some(unknown) = map.keys().find(|name| !known.contains(&name.as_str())) {
        return Err(format!(
            "{key} has an unknown key {unknown:?}; it takes {}",
            known.join(", ")
        ));
    }
    Ok(map)
}

/// The string at `name` in `map`, when there is one.
fn text<'v>(map: &'v Map<String, Value>, name: &str, key: &str) -> Result<Option<&'v str>, String> {
    match map.get(name) {
        None => Ok(None),
        Some(Value::String(text)) => Ok(Some(text)),
        Some(_) => Err(format!("{key} must be a string")),
    }
}

/// The logo file at `path`, read once.
fn logo(path: &str, key: &str) -> Result<Logo, String> {
    let path = Path::new(path);
    if !path.is_absolute() {
        return Err(format!("{key} must be an absolute path"));
    }
    let mut bytes = Vec::new();
    let most = u64::try_from(MAX_LOGO_BYTES).unwrap_or(u64::MAX);
    std::fs::File::open(path)
        .and_then(|file| file.take(most + 1).read_to_end(&mut bytes))
        .map_err(|error| format!("{key} could not be read: {error}"))?;
    Logo::try_from(bytes).map_err(|refusal| format!("{key} is refused: {refusal}"))
}

/// The link at `at`.
fn link(value: &Value, at: usize) -> Result<BrandLink, String> {
    let key = format!("hosted.brand.links[{at}]");
    let map = object(value, &key, &LINK_KEYS)?;
    let label = text(map, "label", &format!("{key}.label"))?
        .ok_or_else(|| format!("{key} needs a label"))?;
    let href =
        text(map, "href", &format!("{key}.href"))?.ok_or_else(|| format!("{key} needs an href"))?;
    let new_tab = match map.get("new_tab") {
        None => false,
        Some(Value::Bool(new_tab)) => *new_tab,
        Some(_) => return Err(format!("{key}.new_tab must be true or false")),
    };
    BrandLink::new(label, href, new_tab).map_err(|refusal| {
        let part = match refusal {
            LinkRefusal::Label => "label",
            LinkRefusal::Href => "href",
        };
        format!("{key}.{part} is refused: {refusal}")
    })
}

/// The links at `hosted.brand.links`.
fn links(value: &Value) -> Result<Vec<BrandLink>, String> {
    let Value::Array(items) = value else {
        return Err("hosted.brand.links must be a list".to_owned());
    };
    if items.len() > MAX_LINKS {
        return Err(format!(
            "hosted.brand.links holds {} links; a brand holds at most {MAX_LINKS}",
            items.len()
        ));
    }
    items
        .iter()
        .enumerate()
        .map(|(at, item)| link(item, at))
        .collect()
}

/// The brand that `hosted.brand` gives, or flare's own without it.
///
/// # Errors
///
/// Returns the problem, naming the key.
pub(crate) fn brand(section: Option<&Value>) -> Result<Brand, String> {
    let Some(section) = section else {
        return Ok(Brand::default());
    };
    let map = object(section, "hosted.brand", &KEYS)?;
    let mut brand = Brand::default();
    if let Some(name) = text(map, "name", "hosted.brand.name")? {
        let name = BrandName::try_from(name)
            .map_err(|refusal| format!("hosted.brand.name is refused: {refusal}"))?;
        brand = brand.with_name(name);
    }
    let light = text(map, "logo", "hosted.brand.logo")?;
    let dark = text(map, "logo_dark", "hosted.brand.logo_dark")?;
    if dark.is_some() && light.is_none() {
        return Err(
            "hosted.brand.logo_dark needs hosted.brand.logo, the logo of the light theme"
                .to_owned(),
        );
    }
    if let Some(path) = light {
        brand = brand.with_logo(logo(path, "hosted.brand.logo")?);
    }
    if let Some(path) = dark {
        brand = brand.with_logo_dark(logo(path, "hosted.brand.logo_dark")?);
    }
    if let Some(accent) = text(map, "accent", "hosted.brand.accent")? {
        let accent = Accent::try_from(accent)
            .map_err(|refusal| format!("hosted.brand.accent is refused: {refusal}"))?;
        brand = brand.with_accent(accent);
    }
    if let Some(value) = map.get("links") {
        brand = brand
            .with_links(links(value)?)
            .map_err(|refusal| format!("hosted.brand.links is refused: {refusal}"))?;
    }
    Ok(brand)
}

#[cfg(test)]
mod tests;
