//! scripts/shipped-licences.sh, which the `ui` job of ci.yml runs on the
//! output of `pnpm -r licenses list --prod --json`. It fails when a shipped
//! package of the ui workspace has a licence outside the list of rule
//! BASE-27 of crumbkit's TypeScript standard, or no licence. These tests feed
//! it a fixture on standard input, so they need neither pnpm nor the
//! workspace's packages.
#![cfg(test)]

#[path = "support/scratch.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::new_without_default,
    reason = "the scratch directory is shared test support, and this test uses part of it"
)]
pub mod loopback_scratch;
#[path = "support/run.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::new_without_default,
    reason = "the run helper is test support, and this test uses part of it"
)]
pub mod run;

use run::{Home, search_path};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Runs the script with `listing` on standard input.
fn check(listing: &serde_json::Value) -> Output {
    check_text(&listing.to_string())
}

/// Runs the script with `text` on standard input.
#[expect(
    clippy::disallowed_methods,
    reason = "the test runs the workflow's script on a fixture"
)]
fn check_text(text: &str) -> Output {
    let mut child = std::process::Command::new("sh")
        .arg(root().join("scripts/shipped-licences.sh"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("sh starts");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

/// The licences step of ci.yml's ui job, from its name to the next step.
fn licences_step() -> String {
    let ci = std::fs::read_to_string(root().join(".github/workflows/ci.yml")).unwrap();
    let ui = ci.split("\n  ui:\n").nth(1).expect("ci.yml has a ui job");
    let step = ui
        .split("- name: licences\n")
        .nth(1)
        .expect("the ui job has a licences step");
    step.split("\n      - ").next().unwrap().to_owned()
}

/// Runs the licences step's command as GitHub runs a `shell: bash` step,
/// in ui/, with a stand-in `pnpm` first on `PATH` whose body is `pnpm`.
#[expect(
    clippy::disallowed_methods,
    reason = "the test runs the workflow step's command with a stand-in pnpm"
)]
fn run_step(pnpm: &str) -> Output {
    let step = licences_step();
    let command = step
        .lines()
        .find_map(|line| line.trim().strip_prefix("run: "))
        .expect("the licences step has a run line");
    let home = Home::new();
    std::fs::create_dir_all(home.path().join("bin")).unwrap();
    home.script("bin/pnpm", pnpm);
    let mut path = std::ffi::OsString::from(home.path().join("bin"));
    path.push(":");
    path.push(search_path());
    std::process::Command::new("bash")
        .args(["--noprofile", "--norc", "-eo", "pipefail", "-c", command])
        .current_dir(root().join("ui"))
        .env("PATH", path)
        .output()
        .unwrap()
}

/// One package as `pnpm licenses list --json` lists it.
fn package(name: &str, licence: &str) -> serde_json::Value {
    serde_json::json!({ "name": name, "versions": ["1.0.0"], "license": licence })
}

fn printed(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn a_shipped_licence_outside_the_list_fails_the_check_and_names_the_package() {
    let listing = serde_json::json!({
        "MIT": [package("react", "MIT")],
        "GPL-3.0": [package("copyleft-widget", "GPL-3.0")],
    });
    let output = check(&listing);
    assert!(!output.status.success(), "{}", printed(&output));
    let said = printed(&output);
    assert!(said.contains("copyleft-widget 1.0.0: GPL-3.0"), "{said}");
    assert!(!said.contains("react"), "{said}");
}

#[test]
fn shipped_licences_on_the_list_pass_the_check() {
    let listing = serde_json::json!({
        "MIT": [package("react", "MIT")],
        "ISC": [package("@ungap/structured-clone", "ISC")],
        "BlueOak-1.0.0": [package("oak", "BlueOak-1.0.0")],
        "(MIT OR GPL-3.0)": [package("either", "(MIT OR GPL-3.0)")],
    });
    let output = check(&listing);
    assert!(output.status.success(), "{}", printed(&output));
}

#[test]
fn a_shipped_package_with_no_licence_fails_the_check() {
    let listing = serde_json::json!({ "Unknown": [package("nameless", "Unknown")] });
    let output = check(&listing);
    assert!(!output.status.success(), "{}", printed(&output));
    assert!(printed(&output).contains("nameless 1.0.0: Unknown"));
}

#[test]
fn an_empty_listing_or_one_that_names_no_package_fails_the_check() {
    for text in ["", "{}", "[]", "{\"MIT\": []}"] {
        let output = check_text(text);
        assert!(!output.status.success(), "{text:?} passed");
        assert!(
            printed(&output).contains("the licence listing names no shipped package"),
            "{text:?}: {}",
            printed(&output)
        );
    }
}

#[test]
fn the_licences_step_fails_when_pnpm_fails_or_prints_nothing_and_passes_a_good_listing() {
    assert!(
        licences_step().contains("shell: bash"),
        "the licences step does not run under bash with pipefail"
    );
    let failed =
        run_step("printf '{\"MIT\": [{\"name\": \"react\", \"versions\": [\"1\"]}]}'\nexit 1\n");
    assert!(!failed.status.success(), "{}", printed(&failed));
    let silent = run_step("exit 0\n");
    assert!(!silent.status.success(), "{}", printed(&silent));
    let good = run_step("printf '{\"MIT\": [{\"name\": \"react\", \"versions\": [\"1\"]}]}'\n");
    assert!(good.status.success(), "{}", printed(&good));
}

#[test]
fn the_ui_job_checks_the_shipped_licences_after_it_installs() {
    let ci = std::fs::read_to_string(root().join(".github/workflows/ci.yml")).unwrap();
    let ui = ci.split("\n  ui:\n").nth(1).expect("ci.yml has a ui job");
    let ui = ui.split("\n\n  ").next().unwrap();
    let install = ui
        .find("pnpm install --frozen-lockfile")
        .expect("the ui job installs");
    let licences = ui
        .find("pnpm -r licenses list --prod --json | sh ../scripts/shipped-licences.sh")
        .expect("the ui job checks the shipped licences");
    assert!(install < licences, "the licence check runs before install");
}
