//! Embeds the pages' scripts: every file Vite wrote to
//! `ui/flare/dist/assets`, and the names of the six entry files, reading,
//! comments, inbox, seen, sharing and menus, from Vite's manifest. flare-server serves each file at
//! `/flare/assets/<file>`.
//!
//! With no bundle, which is the case when Node has not run, the build warns
//! and embeds nothing, so pages show plain, uncoloured code. With
//! `FLARE_REQUIRE_UI=1` a missing bundle fails the build, and so does a
//! bundle in which a file that the manifest names is missing or empty.
//! CI's reading job and the Release workflow set it. Any other build that
//! will serve readers must set it itself.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The manifest's key for the reading entry module.
const ENTRY_SOURCE: &str = "src/main.ts";

/// The manifest's key for the comments entry module.
const COMMENTS_SOURCE: &str = "src/comments.tsx";

/// The manifest's key for the Inbox page's entry module.
const INBOX_SOURCE: &str = "src/inbox.tsx";

/// The manifest's key for the entry module that stores a reading page's
/// seen marker.
const SEEN_SOURCE: &str = "src/seen.ts";

/// The manifest's key for the entry module that draws the Share button and
/// the sharing dialog.
const SHARING_SOURCE: &str = "src/sharing.tsx";

/// The manifest's key for the entry module of the header's menus.
const MENUS_SOURCE: &str = "src/menus.ts";

/// Why the bundle could not be embedded.
#[derive(Debug)]
pub(crate) enum Missing {
    /// The manifest is absent: Vite has not built the bundle.
    NotBuilt(PathBuf),
    /// The manifest or a file could not be read or understood.
    Broken(String),
}

impl std::fmt::Display for Missing {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotBuilt(path) => write!(
                formatter,
                "the reading page's script is not built ({} is missing); run `pnpm install && pnpm run build` in ui/",
                path.display()
            ),
            Self::Broken(reason) => formatter.write_str(reason),
        }
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "a build script reads Cargo's variables from its environment; it has no snapshot"
)]
fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// Tells Cargo `line`, such as a warning, an error or a rerun rule. A build
/// script talks to Cargo on standard output, and Clippy allows it there.
fn tell(line: &str) {
    println!("cargo::{line}");
}

fn main() {
    tell("rerun-if-env-changed=FLARE_REQUIRE_UI");
    let Some(manifest_dir) = variable("CARGO_MANIFEST_DIR") else {
        tell("error=Cargo did not set CARGO_MANIFEST_DIR");
        return;
    };
    let Some(out_dir) = variable("OUT_DIR") else {
        tell("error=Cargo did not set OUT_DIR");
        return;
    };
    let dist = Path::new(&manifest_dir).join("../../ui/flare/dist");
    tell(&format!("rerun-if-changed={}", watched(&dist).display()));
    let manifest = dist.join(".vite/manifest.json");
    let source = match embedded(&dist, &manifest) {
        Ok(source) => source,
        Err(missing) => {
            let required = variable("FLARE_REQUIRE_UI").as_deref() == Some("1");
            if required {
                tell(&format!("error=FLARE_REQUIRE_UI=1 and {missing}"));
                return;
            }
            tell(&format!(
                "warning={missing}; pages will show plain, uncoloured code"
            ));
            String::from(
                "pub(crate) const ENTRY: Option<&str> = None;\npub(crate) const COMMENTS: Option<&str> = None;\npub(crate) const INBOX: Option<&str> = None;\npub(crate) const SEEN: Option<&str> = None;\npub(crate) const SHARING: Option<&str> = None;\npub(crate) const MENUS: Option<&str> = None;\npub(crate) static FILES: &[(&str, &[u8])] = &[];\n",
            )
        }
    };
    let target = Path::new(&out_dir).join("ui_assets.rs");
    #[expect(
        clippy::disallowed_methods,
        reason = "a build script writes its generated source to OUT_DIR, which Cargo owns and rebuilds"
    )]
    if let Err(error) = std::fs::write(&target, source) {
        tell(&format!(
            "error=could not write {}: {error}",
            target.display()
        ));
    }
}

/// The folder that Cargo watches for the bundle: `dist` once Vite has
/// written it, and otherwise the folder that holds it, ui/flare, where Vite
/// creates it. Cargo watches every file under a watched folder, following
/// symbolic links such as those in `node_modules`, so a new or changed
/// manifest or script, or any other write under the folder, runs the build
/// script again. Cargo runs a build
/// script again on every build while a path it watches is missing, so the
/// script watches only a folder that exists.
pub(crate) fn watched(dist: &Path) -> &Path {
    match dist.parent() {
        Some(parent) if !dist.exists() => parent,
        _ => dist,
    }
}

/// The file that the manifest names for the entry module `source`, without
/// its `assets/` directory.
fn entry_file<'a>(
    parsed: &'a serde_json::Value,
    manifest: &Path,
    source: &str,
) -> Result<&'a str, Missing> {
    parsed
        .get(source)
        .and_then(|entry| entry.get("file"))
        .and_then(serde_json::Value::as_str)
        .and_then(|file| file.strip_prefix("assets/"))
        .ok_or_else(|| {
            Missing::Broken(format!(
                "{} names no entry file for {source}",
                manifest.display()
            ))
        })
}

/// The generated source that embeds the bundle in `dist`.
pub(crate) fn embedded(dist: &Path, manifest: &Path) -> Result<String, Missing> {
    let text = match std::fs::read_to_string(manifest) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(Missing::NotBuilt(manifest.to_path_buf()));
        }
        Err(error) => {
            return Err(Missing::Broken(format!(
                "could not read {}: {error}",
                manifest.display()
            )));
        }
    };
    let parsed: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| Missing::Broken(format!("{} is not JSON: {error}", manifest.display())))?;
    let entry = entry_file(&parsed, manifest, ENTRY_SOURCE)?;
    let comments = entry_file(&parsed, manifest, COMMENTS_SOURCE)?;
    let inbox = entry_file(&parsed, manifest, INBOX_SOURCE)?;
    let seen = entry_file(&parsed, manifest, SEEN_SOURCE)?;
    let sharing = entry_file(&parsed, manifest, SHARING_SOURCE)?;
    let menus = entry_file(&parsed, manifest, MENUS_SOURCE)?;
    let assets = dist.join("assets");
    let listing = std::fs::read_dir(&assets).map_err(|error| {
        Missing::Broken(format!("could not list {}: {error}", assets.display()))
    })?;
    let mut files = Vec::new();
    for item in listing {
        let item = item.map_err(|error| {
            Missing::Broken(format!("could not list {}: {error}", assets.display()))
        })?;
        let path = item.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if path.is_file() {
            let length = path
                .metadata()
                .map_err(|error| {
                    Missing::Broken(format!("could not read {}: {error}", path.display()))
                })?
                .len();
            if length == 0 {
                return Err(Missing::Broken(format!("{} is empty", path.display())));
            }
            let absolute = path.canonicalize().map_err(|error| {
                Missing::Broken(format!("could not resolve {}: {error}", path.display()))
            })?;
            files.push((name.to_owned(), absolute));
        }
    }
    files.sort();
    // The manifest names the entry files and every file that they import,
    // and a page whose import is missing runs none of the script.
    for file in parsed
        .as_object()
        .into_iter()
        .flat_map(serde_json::Map::values)
        .filter_map(|module| module.get("file")?.as_str()?.strip_prefix("assets/"))
    {
        if !files.iter().any(|(name, _)| name == file) {
            return Err(Missing::Broken(format!(
                "{} is missing, and {} names it",
                assets.join(file).display(),
                manifest.display()
            )));
        }
    }
    let mut source = format!(
        "pub(crate) const ENTRY: Option<&str> = Some({entry:?});\npub(crate) const COMMENTS: Option<&str> = Some({comments:?});\npub(crate) const INBOX: Option<&str> = Some({inbox:?});\npub(crate) const SEEN: Option<&str> = Some({seen:?});\npub(crate) const SHARING: Option<&str> = Some({sharing:?});\npub(crate) const MENUS: Option<&str> = Some({menus:?});\n"
    );
    source.push_str("pub(crate) static FILES: &[(&str, &[u8])] = &[\n");
    for (name, path) in &files {
        let _ = writeln!(
            source,
            "    ({name:?}, include_bytes!({:?})),",
            path.display().to_string()
        );
    }
    source.push_str("];\n");
    Ok(source)
}
