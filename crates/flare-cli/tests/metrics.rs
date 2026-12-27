//! `flare metrics` totals the Flare EMF lines of a log by day and metric,
//! skips every other line and says how many it skipped, and reads files or
//! standard input. The `hosted_stores` test shows that `flare serve` with
//! `log.metrics` writes those lines as bare JSON on standard error, and
//! without it writes none.
#![cfg(test)]

#[path = "support/scratch.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::new_without_default,
    reason = "the scratch directory is shared test support, and these tests use part of it"
)]
pub mod loopback_scratch;
#[path = "support/run.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::new_without_default,
    reason = "the run helper is test support, and each test file uses part of it"
)]
pub mod run;

use run::{Home, Ran};
use serde_json::{Value, json};
use std::io::Write as _;
use std::process::Stdio;

/// 2026-11-23T09:00:00Z and 2026-11-24T09:00:00Z, in milliseconds.
const MONDAY: u64 = 1_795_424_400_000;
const TUESDAY: u64 = MONDAY + 86_400_000;

/// A Flare EMF line of `metric` at `millis`, as flare-server writes it.
fn emf(metric: &str, millis: u64) -> String {
    json!({
        "_aws": {
            "Timestamp": millis,
            "CloudWatchMetrics": [{
                "Namespace": "Flare",
                "Dimensions": [[]],
                "Metrics": [{"Name": metric, "Unit": "Count"}],
            }],
        },
        metric: 1,
    })
    .to_string()
}

/// A log of five Flare lines over two days and four other lines.
fn log_text() -> String {
    [
        "2026-11-23T09:00:00.000000Z  INFO flare serves this board".to_owned(),
        emf("PagesViewed", MONDAY),
        emf("PagesViewed", MONDAY),
        "2026-11-23T09:00:00.100000Z  INFO served request=1 method=GET route=\"/up\" status=200 ms=0".to_owned(),
        emf("SignIns", MONDAY),
        emf("PagesViewed", TUESDAY),
        emf("Other", TUESDAY).replace("\"Flare\"", "\"Elsewhere\""),
        r#"{"_aws":{"Timestamp":1795424400000,"#.to_owned(),
        emf("SharesCreated", TUESDAY),
    ]
    .join("\n")
        + "\n"
}

/// The JSON document a run printed.
fn document(ran: &Ran) -> Value {
    ran.assert_ok();
    serde_json::from_str(ran.stdout.trim()).unwrap()
}

/// The `(metric, count)` totals of a document.
fn totals(document: &Value) -> Vec<(String, u64)> {
    document["summary"]["totals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|total| {
            (
                total["metric"].as_str().unwrap().to_owned(),
                total["count"].as_u64().unwrap(),
            )
        })
        .collect()
}

#[test]
fn flare_metrics_totals_each_metric_by_day_newest_first_and_reports_the_lines_it_skipped() {
    let home = Home::new();
    let file = home.path().join("flare.log");
    run::write(&file, &log_text());
    let printed = document(&home.run(&["metrics", file.to_str().unwrap(), "--json"]));
    assert_eq!(printed["schema"], "flare/metrics/v1", "{printed}");
    assert_eq!(
        printed["data"],
        json!([
            {"day": "2026-11-24", "metric": "PagesViewed", "count": 1},
            {"day": "2026-11-24", "metric": "SharesCreated", "count": 1},
            {"day": "2026-11-23", "metric": "PagesViewed", "count": 2},
            {"day": "2026-11-23", "metric": "SignIns", "count": 1},
        ]),
        "{printed}"
    );
    assert_eq!(
        totals(&printed),
        [
            ("PagesViewed".to_owned(), 3),
            ("SharesCreated".to_owned(), 1),
            ("SignIns".to_owned(), 1),
        ]
    );
    assert_eq!(printed["summary"]["lines"], 9);
    assert_eq!(printed["summary"]["skipped"], 4);

    let text = home.run(&["metrics", file.to_str().unwrap()]);
    text.assert_ok();
    assert!(text.stdout.contains("2026-11-24"), "{}", text.all());
    assert!(text.stdout.contains("PagesViewed"), "{}", text.all());
    assert!(text.all().contains("skipped 4"), "{}", text.all());
}

#[test]
fn flare_metrics_with_a_limit_prints_the_newest_days_every_total_and_the_count_line() {
    let home = Home::new();
    let file = home.path().join("flare.log");
    run::write(&file, &log_text());
    let path = file.to_str().unwrap();
    let text = home.run(&["metrics", path, "--limit", "1"]);
    text.assert_ok();
    for total in ["PagesViewed: 3", "SharesCreated: 1", "SignIns: 1"] {
        assert!(text.stdout.contains(total), "{total}: {}", text.all());
    }
    assert!(text.stdout.contains("2026-11-24"), "{}", text.all());
    assert!(!text.stdout.contains("2026-11-23"), "{}", text.all());
    let all = format!("1 of 4 metric counts; `flare metrics {path} --all` prints every one");
    assert!(text.stderr.starts_with(&all), "{}", text.all());
}

#[test]
fn flare_metrics_json_keeps_up_to_ten_thousand_rows_without_all() {
    let home = Home::new();
    let lines: Vec<String> = (0..10_001_u64)
        .map(|day| emf("PagesViewed", MONDAY + day * 86_400_000))
        .collect();
    let file = home.path().join("flare.log");
    run::write(&file, &(lines.join("\n") + "\n"));
    let printed = document(&home.run(&["metrics", file.to_str().unwrap(), "--json"]));
    assert_eq!(
        printed["data"].as_array().unwrap().len(),
        10_000,
        "{}",
        printed["total"]
    );
    assert_eq!(printed["total"], 10_001);
    assert_eq!(printed["truncated"], true);
}

#[test]
fn flare_metrics_adds_up_every_file_it_is_given_and_reads_standard_input_without_one() {
    let home = Home::new();
    let older = home.path().join("flare.log.1");
    let newer = home.path().join("flare.log");
    run::write(&older, &log_text());
    run::write(&newer, &(emf("PagesViewed", TUESDAY) + "\n"));
    let both = document(&home.run(&[
        "metrics",
        older.to_str().unwrap(),
        newer.to_str().unwrap(),
        "--json",
    ]));
    assert_eq!(totals(&both)[0], ("PagesViewed".to_owned(), 4), "{both}");
    assert_eq!(both["summary"]["lines"], 10);

    let piped = document(&run_with_input(&home, &["metrics", "--json"], &log_text()));
    assert_eq!(totals(&piped)[0], ("PagesViewed".to_owned(), 3), "{piped}");
    assert_eq!(piped["summary"]["skipped"], 4);
}

#[test]
fn flare_metrics_refuses_a_file_it_cannot_read_and_reads_one_it_can() {
    let home = Home::new();
    let missing = home.path().join("no-such.log");
    let ran = home.run(&["metrics", missing.to_str().unwrap()]);
    ran.assert_failed("flare::metrics::unreadable");
    assert!(ran.all().contains("no-such.log"), "{}", ran.all());
    let json = home.run(&["metrics", missing.to_str().unwrap(), "--json"]);
    json.assert_failed("flare::metrics::unreadable");
    let printed: Value = serde_json::from_str(json.stdout.trim()).unwrap();
    assert_eq!(
        printed["recovery"],
        json!({"kind": "hint", "text": "pass a readable log file"}),
        "{}",
        json.all()
    );
    assert_eq!(
        printed["alternatives"],
        json!([{
            "kind": "after",
            "repair": "pipe the log on standard input",
            "then": {"kind": "run", "call": "flare metrics"},
        }]),
        "{}",
        json.all()
    );
    run::write(&missing, &log_text());
    home.run(&["metrics", missing.to_str().unwrap()])
        .assert_ok();
}

/// Runs the binary with `args` and `input` on its standard input.
fn run_with_input(home: &Home, args: &[&str], input: &str) -> Ran {
    #[expect(
        clippy::disallowed_methods,
        reason = "the test runs the built binary with input on a pipe"
    )]
    let mut child = home
        .command(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    Ran::from(child.wait_with_output().unwrap())
}
