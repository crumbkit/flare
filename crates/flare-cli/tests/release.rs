//! The checks that the release workflow gives each Linux archive: that
//! scripts/glibc-floor.sh reads the highest glibc symbol version a binary
//! needs and fails above the floor, and that release.yml runs it, starts each
//! Linux program in Amazon Linux 2023 and releases one run at a time per tag.
//! The script runs here against a fake `objdump` that prints a fixture file,
//! so these tests need no Linux binary.
#![cfg(test)]

#[path = "support/scratch.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::new_without_default,
    reason = "the scratch directory is shared test support, and these tests use part of it"
)]
pub mod scratch;

use scratch::{Scratch, chmod, write};
use std::path::{Path, PathBuf};
use std::process::Output;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A fake `objdump` that prints the file that `objdump -T <file>` names.
const OBJDUMP: &str = "#!/bin/sh\n[ \"$1\" = -T ] || exit 2\nexec cat \"$2\"\n";

/// Lines in the shape `objdump -T` prints for a Linux program.
fn symbols(versions: &[&str]) -> String {
    let mut text = String::from("\nflare:     file format elf64-x86-64\n\nDYNAMIC SYMBOL TABLE:\n");
    for version in versions {
        text.push_str(&format!(
            "0000000000000000      DF *UND*\t0000000000000000 ({version}) some_call\n"
        ));
    }
    text
}

/// Runs scripts/glibc-floor.sh on a binary whose dynamic symbols name
/// `versions`, with the floor `floor`.
#[expect(
    clippy::disallowed_methods,
    reason = "the test runs the workflow's script with a fake objdump"
)]
fn floor_check(versions: &[&str], floor: &str) -> Output {
    let scratch = Scratch::new();
    let bin = scratch.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    write(&bin.join("objdump"), OBJDUMP.as_bytes());
    chmod(&bin.join("objdump"), 0o755);
    let binary = scratch.path().join("flare");
    write(&binary, symbols(versions).as_bytes());
    std::process::Command::new("sh")
        .arg(root().join("scripts/glibc-floor.sh"))
        .arg(&binary)
        .arg(floor)
        .env_clear()
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .output()
        .expect("sh starts")
}

fn printed(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn the_floor_check_passes_a_binary_whose_highest_glibc_version_is_the_floor_and_prints_it() {
    let output = floor_check(
        &[
            "GLIBC_2.2.5",
            "GLIBC_2.4",
            "GLIBC_2.34",
            "GLIBC_2.17",
            "GLIBC_PRIVATE",
            "GCC_3.0",
        ],
        "2.34",
    );
    assert!(output.status.success(), "{}", printed(&output));
    assert!(
        printed(&output).contains("GLIBC_2.34"),
        "{}",
        printed(&output)
    );
}

#[test]
fn the_floor_check_compares_versions_by_number_so_glibc_2_10_is_above_2_4() {
    let output = floor_check(&["GLIBC_2.4", "GLIBC_2.10"], "2.4");
    assert_eq!(output.status.code(), Some(1), "{}", printed(&output));
    assert!(
        printed(&output).contains("GLIBC_2.10"),
        "{}",
        printed(&output)
    );
}

#[test]
fn the_floor_check_fails_a_binary_that_needs_glibc_2_39_and_names_the_version_and_the_floor() {
    let output = floor_check(&["GLIBC_2.17", "GLIBC_2.39", "GLIBC_2.34"], "2.34");
    assert_eq!(output.status.code(), Some(1), "{}", printed(&output));
    let text = printed(&output);
    assert!(text.contains("GLIBC_2.39"), "{text}");
    assert!(text.contains("2.34"), "{text}");
}

#[test]
fn the_floor_check_fails_a_binary_that_names_no_glibc_version() {
    let output = floor_check(&["GLIBC_PRIVATE", "GLIBCXX_3.4.30", "GCC_3.0"], "2.34");
    assert_eq!(output.status.code(), Some(1), "{}", printed(&output));
    assert!(
        printed(&output).contains("no glibc version"),
        "{}",
        printed(&output)
    );
}

fn release_workflow() -> String {
    std::fs::read_to_string(root().join(".github/workflows/release.yml")).unwrap()
}

#[test]
fn the_release_workflow_checks_each_linux_binary_against_glibc_2_34_and_starts_it_in_amazon_linux_2023()
 {
    let text = release_workflow();
    assert!(
        text.contains("sh scripts/glibc-floor.sh \"target/$TARGET/release/flare\" 2.34"),
        "release.yml does not run the glibc floor check on the built binary"
    );
    assert!(
        text.contains("public.ecr.aws/amazonlinux/amazonlinux:2023@sha256:"),
        "release.yml does not pin Amazon Linux 2023 by digest"
    );
    assert!(
        text.contains("scripts/glibc-floor.sh]"),
        "a pull request that changes the floor check does not run release.yml"
    );
}

#[test]
fn the_release_job_runs_one_at_a_time_per_tag_and_never_cancels_a_running_release() {
    let text = release_workflow();
    let release = text
        .split("\n  release:\n")
        .nth(1)
        .expect("release.yml has a release job");
    assert!(
        release.contains("group: release-${{ needs.version.outputs.tag }}"),
        "the release job has no concurrency group per tag"
    );
    assert!(
        release.contains("cancel-in-progress: false"),
        "the release job's concurrency group may cancel a running release"
    );
}
