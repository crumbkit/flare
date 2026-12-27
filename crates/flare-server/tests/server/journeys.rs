//! How journey tests start Playwright. Each journey writes to its own
//! output folder, because Playwright empties that folder when a run starts
//! and journey tests run at once.

use std::path::Path;

use crate::journey::journey;

/// The value that follows `--output` in `command`'s arguments.
fn output(command: &std::process::Command) -> String {
    let args: Vec<_> = command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let at = args
        .iter()
        .position(|arg| arg == "--output")
        .expect("the journey command names an output folder");
    args[at + 1].clone()
}

#[test]
fn two_journeys_at_once_keep_their_own_files_because_each_names_its_own_output_folder() {
    let access = journey("ui", "access.spec.ts");
    let brand = journey("ui", "brand.spec.ts");
    assert_eq!(output(access.command()), "test-results/access");
    assert_eq!(output(brand.command()), "test-results/brand");
    assert!(
        access
            .command()
            .get_args()
            .any(|arg| arg == "tests/acceptance/access.spec.ts"),
        "the access journey runs another spec"
    );
}

#[test]
fn every_journey_test_starts_playwright_through_the_journey_helper() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut starts = Vec::new();
    for folder in ["server", "support"] {
        for entry in std::fs::read_dir(tests.join(folder)).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name == "journey.rs" || name == "journeys.rs" {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            if text.contains("\"playwright\"") {
                starts.push(format!("{folder}/{name}"));
            }
        }
    }
    assert!(
        starts.is_empty(),
        "these files start Playwright without the journey helper: {starts:?}"
    );
}
