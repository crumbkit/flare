//! The build script's reading of Vite's bundle: every file that the
//! manifest names is embedded, a file that is missing or empty fails the
//! build when `FLARE_REQUIRE_UI=1`, and the script asks Cargo to watch only
//! a folder that exists. The tests call the build script's own functions on
//! a bundle of their own.
#![cfg(test)]
#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "BASE-5: test code"))]

#[path = "../build.rs"]
#[expect(
    dead_code,
    reason = "the tests call the part of the build script that reads the bundle"
)]
mod build;
#[path = "support/scratch.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::new_without_default,
    reason = "the scratch directory is shared test support, and these tests use part of it"
)]
pub mod loopback_scratch;

use loopback_scratch::Scratch;
use serde_json::json;
use std::path::PathBuf;

/// The six entry modules, each with the file that Vite wrote for it.
const ENTRIES: [(&str, &str); 6] = [
    ("src/main.ts", "reading-00000001.js"),
    ("src/comments.tsx", "comments-00000002.js"),
    ("src/inbox.tsx", "inbox-00000003.js"),
    ("src/seen.ts", "seen-00000004.js"),
    ("src/sharing.tsx", "sharing-00000005.js"),
    ("src/menus.ts", "menus-00000006.js"),
];

/// A file that the entries import.
const CHUNK: &str = "client-00000007.js";

/// A bundle as Vite writes it: six entry files, one shared file and the
/// manifest that names them.
struct Bundle {
    scratch: Scratch,
}

impl Bundle {
    fn new() -> Self {
        let bundle = Self {
            scratch: Scratch::new(),
        };
        std::fs::create_dir_all(bundle.dist().join("assets")).unwrap();
        std::fs::create_dir_all(bundle.dist().join(".vite")).unwrap();
        let mut manifest = json!({ "_client.js": { "file": format!("assets/{CHUNK}") } });
        bundle.write(&format!("assets/{CHUNK}"), "export {};");
        for (source, file) in ENTRIES {
            manifest[source] = json!({ "file": format!("assets/{file}"), "isEntry": true });
            bundle.write(&format!("assets/{file}"), "export {};");
        }
        bundle.write(".vite/manifest.json", &manifest.to_string());
        bundle
    }

    fn dist(&self) -> PathBuf {
        self.scratch.path().join("dist")
    }

    fn write(&self, file: &str, text: &str) {
        std::fs::write(self.dist().join(file), text).unwrap();
    }

    fn remove(&self, file: &str) {
        std::fs::remove_file(self.dist().join(file)).unwrap();
    }

    /// The generated source, or why the build script refuses the bundle.
    fn embedded(&self) -> Result<String, String> {
        let dist = self.dist();
        build::embedded(&dist, &dist.join(".vite/manifest.json"))
            .map_err(|missing| missing.to_string())
    }
}

#[test]
fn a_whole_bundle_is_embedded_with_every_file_that_the_manifest_names() {
    let source = Bundle::new().embedded().unwrap();
    for (_, file) in ENTRIES {
        assert!(source.contains(file), "{source}");
    }
    assert!(source.contains(CHUNK), "{source}");
}

#[test]
fn a_bundle_without_its_manifest_is_refused_as_not_built() {
    let bundle = Bundle::new();
    bundle.remove(".vite/manifest.json");
    let refused = bundle.embedded().unwrap_err();
    assert!(refused.contains("is not built"), "{refused}");
}

#[test]
fn a_bundle_that_lacks_a_file_the_manifest_names_is_refused_with_the_files_name() {
    for file in ENTRIES.map(|(_, file)| file).into_iter().chain([CHUNK]) {
        let bundle = Bundle::new();
        bundle.remove(&format!("assets/{file}"));
        let refused = bundle.embedded().unwrap_err();
        assert!(refused.contains(file), "{refused}");
        assert!(refused.contains("is missing"), "{refused}");
    }
}

#[test]
fn a_bundle_with_an_empty_file_is_refused_with_the_files_name() {
    for file in ENTRIES.map(|(_, file)| file).into_iter().chain([CHUNK]) {
        let bundle = Bundle::new();
        bundle.write(&format!("assets/{file}"), "");
        let refused = bundle.embedded().unwrap_err();
        assert!(refused.contains(file), "{refused}");
        assert!(refused.contains("is empty"), "{refused}");
    }
}

#[test]
fn the_build_script_watches_the_bundle_when_vite_has_built_it() {
    let bundle = Bundle::new();
    let dist = bundle.dist();
    assert_eq!(build::watched(&dist), dist.as_path());
}

#[test]
fn without_a_bundle_the_build_script_watches_the_folder_that_vite_writes_it_into() {
    let scratch = Scratch::new();
    let dist = scratch.path().join("dist");
    let watched = build::watched(&dist);
    assert_eq!(watched, scratch.path());
    assert!(watched.is_dir(), "{}", watched.display());
}
