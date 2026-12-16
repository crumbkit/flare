//! The checks that flare's standards.toml adopts the Rust standards and the
//! rules of crumbkit's standard for each crumbkit crate flare uses, that
//! scripts/compliance-results.sh gives each rule that a CI job checks, and
//! each case of the suite `gates`, its job's result, that each of those jobs
//! runs in every run that reports, and that the `skill` job runs the skill
//! check that KIT-SKILL-1 names.
#![cfg(test)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Each rule that CI judges, with every job that runs one of its checks, in
/// the order the script prints them. The shared lane's clippy and tests
/// judge every adopted rule of crumbkit's standard but KIT-SKILL-1, whose
/// check is the `skill` job, and KIT-1 and KIT-3, which a review in
/// standards.toml judges instead. The shared lane's clippy, deny and tests
/// judge the Rust standards' rules too. PROC-1 also takes the `flare` job's
/// result, because that job runs the `serve` and flare-board tests that its
/// binding names, which the lane leaves out.
const JOB_RULES: [(&str, &[&str]); 14] = [
    ("crumbkit/KIT-2", &["lane"]),
    ("crumbkit/KIT-4", &["lane"]),
    ("crumbkit/KIT-5", &["lane"]),
    ("crumbkit/KIT-6", &["lane"]),
    ("crumbkit/KIT-7", &["lane"]),
    ("crumbkit/KIT-DUR-1", &["lane"]),
    ("crumbkit/KIT-DUR-2", &["lane"]),
    ("crumbkit/KIT-PROC-1", &["lane"]),
    ("rust-standards/DUR-1", &["lane"]),
    ("rust-standards/DUR-4", &["lane"]),
    ("rust-standards/SVC-1", &["lane"]),
    ("rust-standards/SVC-12", &["lane"]),
    ("crumbkit/KIT-SKILL-1", &["skill"]),
    ("rust-standards/PROC-1", &["lane", "flare"]),
];

/// The rule bound in rust-standards.toml that `trew report` judges by the
/// version pin in its index.
const PINNED_RULE: &str = "rust-standards/BASE-58";

/// The bound rule that no job or review judges, so the report reads it as
/// stale. standards.toml says what it needs.
const UNJUDGED_RULE: &str = "rust-standards/BASE-24";

/// The cases of the suite `gates`, in the order the script prints them. Each
/// is the job of ci.yml with that name, and the ruleset of main requires all
/// of them.
const GATES: [&str; 6] = ["board", "lane", "flare", "reading", "ui", "hosted"];

/// The jobs whose results the script takes, in the order CI passes them:
/// the cases of the suite `gates` and the `skill` job, which is not required.
const JOBS: [&str; 7] = ["board", "lane", "flare", "reading", "ui", "hosted", "skill"];

/// Each profile of crumbkit 0.6.10 with the prefix of its rule ids. The
/// `crumbkit` profile's ids are `KIT-<number>`, so it comes last.
const PROFILES: [(&str, &str); 4] = [
    ("crumbkit-durable", "KIT-DUR-"),
    ("crumbkit-process", "KIT-PROC-"),
    ("crumbkit-skills", "KIT-SKILL-"),
    ("crumbkit", "KIT-"),
];

/// The repository's root.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Returns the text of the file `name` under the repository root.
fn text(name: &str) -> String {
    std::fs::read_to_string(root().join(name))
        .unwrap_or_else(|error| panic!("{name} is in the repository: {error}"))
}

/// Returns the table that the file `name` under the repository root holds.
fn table(name: &str) -> toml::Table {
    text(name)
        .parse()
        .unwrap_or_else(|error| panic!("{name} is valid TOML: {error}"))
}

/// Returns the strings of the array that `table` holds under `key`.
fn strings(table: &toml::Table, key: &str) -> BTreeSet<String> {
    table
        .get(key)
        .and_then(toml::Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(|value| value.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// Returns the tables of the array of tables `key` in `table`.
fn tables<'a>(table: &'a toml::Table, key: &str) -> Vec<&'a toml::Table> {
    table
        .get(key)
        .and_then(toml::Value::as_array)
        .map(|values| values.iter().filter_map(toml::Value::as_table).collect())
        .unwrap_or_default()
}

/// Returns the string that `table` holds under `key`.
fn string<'a>(table: &'a toml::Table, key: &str) -> &'a str {
    table
        .get(key)
        .and_then(toml::Value::as_str)
        .unwrap_or_else(|| panic!("the table gives no string `{key}`: {table:?}"))
}

/// Returns the `standards` table of crumbkit-standards.toml.
fn map_standards(map: &toml::Table) -> &toml::Table {
    map.get("standards")
        .and_then(toml::Value::as_table)
        .expect("the map names its standards")
}

/// Returns the profile whose rules `rule` belongs to.
fn profile_of(rule: &str) -> &'static str {
    PROFILES
        .iter()
        .find(|(_, prefix)| {
            rule.strip_prefix(prefix)
                .is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit()))
        })
        .map(|(profile, _)| *profile)
        .unwrap_or_else(|| panic!("{rule} belongs to no profile of crumbkit 0.6.10"))
}

/// Returns the ids of the rules that the index standards/crumbkit.toml
/// lists for the profiles that crumbkit-standards.toml adopts.
fn adopted_rules() -> BTreeSet<String> {
    let profiles = strings(&table("crumbkit-standards.toml"), "profiles");
    let index = table("standards/crumbkit.toml");
    let rules = index
        .get("rules")
        .and_then(toml::Value::as_table)
        .expect("the index lists its rules under [rules]");
    rules
        .keys()
        .filter(|rule| profiles.contains(profile_of(rule)))
        .cloned()
        .collect()
}

/// Returns the full names of the rules that a `[[review]]` of
/// standards.toml judges.
fn reviewed_rules() -> BTreeSet<String> {
    tables(&table("standards.toml"), "review")
        .into_iter()
        .map(|review| string(review, "rule").to_owned())
        .collect()
}

#[test]
fn standards_toml_adopts_the_rust_typescript_and_crumbkit_standards_with_their_indexes() {
    let standards = table("standards.toml");
    assert_eq!(string(&standards, "schema"), "trew/standards/v2");
    assert_eq!(string(&standards, "repository"), "crumbkit/flare");
    let adopted: Vec<(&str, &str)> = tables(&standards, "adopt")
        .into_iter()
        .map(|adopt| (string(adopt, "file"), string(adopt, "index")))
        .collect();
    assert_eq!(
        adopted,
        [
            ("rust-standards.toml", "standards/rust-standards.toml"),
            ("crumbkit-standards.toml", "standards/crumbkit.toml"),
            (
                "ui/typescript-standards.toml",
                "standards/typescript-standards.toml"
            ),
            ("repo-standards.toml", "standards/repo-standards.toml"),
        ]
    );
    for (_, index) in &adopted {
        assert_eq!(
            string(&table(index), "schema"),
            "trew/index/v3",
            "{index} is a trew/index/v3 index, which names each rule's profile"
        );
    }
    let map = table("crumbkit-standards.toml");
    assert_eq!(string(&map, "schema"), "crumbkit/adoption/v1");
    let version = map_standards(&map);
    assert_eq!(string(version, "version"), "0.6.10");
    assert_eq!(
        string(version, "commit"),
        string(&table("standards/crumbkit.toml"), "commit"),
        "the map and the index name the same crumbkit commit"
    );
}

#[test]
fn crumbkit_standards_toml_binds_each_rule_of_each_adopted_profile_once() {
    let map = table("crumbkit-standards.toml");
    let bound: Vec<String> = tables(&map, "binding")
        .into_iter()
        .map(|binding| string(binding, "rule").to_owned())
        .collect();
    let unique: BTreeSet<String> = bound.iter().cloned().collect();
    assert_eq!(
        bound.len(),
        unique.len(),
        "a rule is bound twice: {bound:?}"
    );
    assert_eq!(unique, adopted_rules());
}

/// Returns each crumbkit crate with a profile that a package of the
/// workspace names as a normal or build dependency: the crates whose
/// profiles KIT-7 asks flare to adopt. A dev-dependency such as
/// crumbkit-test, and a crate with no profile such as crumbkit-usage, need
/// none.
#[expect(
    clippy::disallowed_methods,
    reason = "the test runs cargo metadata, as KIT-7's check names it"
)]
fn profiled_dependencies() -> BTreeSet<String> {
    let output = Command::new(env!("CARGO"))
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--offline",
        ])
        .current_dir(root())
        .output()
        .expect("cargo starts");
    assert!(output.status.success(), "{output:?}");
    let metadata: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("cargo metadata prints JSON");
    let packages = metadata["packages"].as_array().expect("a packages array");
    packages
        .iter()
        .flat_map(|package| package["dependencies"].as_array().into_iter().flatten())
        .filter(|dependency| dependency["kind"].is_null() || dependency["kind"] == "build")
        .filter_map(|dependency| dependency["name"].as_str())
        .filter(|name| PROFILES.iter().any(|(profile, _)| profile == name))
        .map(str::to_owned)
        .collect()
}

#[test]
fn crumbkit_standards_toml_adopts_the_profile_of_each_crumbkit_crate_flare_uses() {
    assert_eq!(
        strings(&table("crumbkit-standards.toml"), "profiles"),
        profiled_dependencies(),
        "KIT-7: crumbkit-standards.toml's `profiles` names each crumbkit crate with a \
         profile that crates/*/Cargo.toml names as a normal or build dependency"
    );
}

/// Returns the name of each crumbkit crate that the workspace names
/// directly, of any kind, with the version Cargo.lock holds for it.
fn locked_crumbkit_crates() -> Vec<(String, String)> {
    let lock = table("Cargo.lock");
    let packages = tables(&lock, "package");
    let workspace = table("Cargo.toml");
    let named: BTreeSet<String> = workspace
        .get("workspace")
        .and_then(|workspace| workspace.get("dependencies"))
        .and_then(toml::Value::as_table)
        .expect("Cargo.toml names its workspace dependencies")
        .keys()
        .filter(|name| name.starts_with("crumbkit"))
        .cloned()
        .collect();
    assert!(!named.is_empty(), "the workspace names no crumbkit crate");
    named
        .into_iter()
        .map(|name| {
            let versions: Vec<&str> = packages
                .iter()
                .filter(|package| string(package, "name") == name)
                .map(|package| string(package, "version"))
                .collect();
            assert_eq!(
                versions.len(),
                1,
                "Cargo.lock holds one {name}: {versions:?}"
            );
            let version = versions.first().map(|version| (*version).to_owned());
            (name, version.unwrap_or_default())
        })
        .collect()
}

#[test]
fn cargo_lock_holds_the_crumbkit_version_that_crumbkit_standards_toml_names() {
    let map = table("crumbkit-standards.toml");
    let version = string(map_standards(&map), "version");
    for (name, locked) in locked_crumbkit_crates() {
        assert_eq!(
            locked, version,
            "Cargo.lock holds {name} {locked}, and crumbkit-standards.toml adopts crumbkit \
             {version}; move the map, its commit and standards/crumbkit.toml with the crate"
        );
    }
}

/// Returns the full names of the rules of `standard` that a CI job judges.
fn job_rules(standard: &str) -> BTreeSet<String> {
    JOB_RULES
        .iter()
        .filter(|(rule, _)| rule.starts_with(&format!("{standard}/")))
        .map(|(rule, _)| (*rule).to_owned())
        .collect()
}

#[test]
fn each_crumbkit_rule_takes_a_jobs_result_or_a_review_and_never_both() {
    let jobs = job_rules("crumbkit");
    let reviewed: BTreeSet<String> = reviewed_rules()
        .into_iter()
        .filter(|rule| rule.starts_with("crumbkit/"))
        .collect();
    assert!(
        jobs.is_disjoint(&reviewed),
        "a rule that a job checks takes the job's result, not a review: {:?}",
        jobs.intersection(&reviewed).collect::<Vec<_>>()
    );
    let judged: BTreeSet<String> = jobs.union(&reviewed).cloned().collect();
    let adopted: BTreeSet<String> = adopted_rules()
        .into_iter()
        .map(|rule| format!("crumbkit/{rule}"))
        .collect();
    assert_eq!(judged, adopted);
}

#[test]
fn each_bound_rust_rule_is_judged_once_or_named_as_unjudged() {
    let map = table("rust-standards.toml");
    let bound: BTreeSet<String> = tables(&map, "binding")
        .into_iter()
        .map(|binding| format!("rust-standards/{}", string(binding, "rule")))
        .collect();
    let mut covered = job_rules("rust-standards");
    for rule in reviewed_rules()
        .into_iter()
        .filter(|rule| rule.starts_with("rust-standards/"))
        .chain([PINNED_RULE.to_owned(), UNJUDGED_RULE.to_owned()])
    {
        assert!(covered.insert(rule.clone()), "{rule} is judged twice");
    }
    assert_eq!(covered, bound);
}

#[test]
fn the_lane_and_flare_jobs_run_the_checks_that_their_rules_name() {
    assert!(
        ci_job("lane").contains("uses: crumbkit/rust-standards/.github/workflows/rust-lane.yml@"),
        "the `lane` job calls the shared lane, which runs clippy, deny and the tests"
    );
    let flare = ci_job("flare");
    for tests in ["package(flare-board)", "binary_id(flare-cli::serve)"] {
        assert!(
            flare.contains(tests),
            "PROC-1: the `flare` job runs the tests {tests}"
        );
    }
}

/// Returns the lines of the job `name` in .github/workflows/ci.yml, from its
/// key to the next line that is indented as little as the key, which is the
/// next job or the comment above it.
fn ci_job(name: &str) -> String {
    let ci = text(".github/workflows/ci.yml");
    let key = format!("  {name}:");
    let lines: Vec<&str> = ci
        .lines()
        .skip_while(|line| *line != key)
        .skip(1)
        .take_while(|line| line.is_empty() || line.starts_with("   "))
        .collect();
    assert!(!lines.is_empty(), "ci.yml has a `{name}` job");
    lines.join("\n")
}

#[test]
fn the_skill_job_runs_the_skill_check_that_kit_skill_1_names() {
    assert!(
        ci_job("skill").contains("run: cargo crumbkit tool-skill check --bin flare"),
        "KIT-SKILL-1: the `skill` job of ci.yml runs `cargo crumbkit tool-skill check --bin flare`"
    );
}

#[test]
fn each_job_whose_result_the_script_takes_runs_in_every_run_and_hides_no_failure() {
    for job in JOBS {
        for line in ci_job(job).lines() {
            assert!(
                !line.starts_with("    if:"),
                "the `{job}` job skips some runs, such as the daily schedule, and the report of a \
                 run on main that skips it has no result for what it judges: {line}"
            );
            assert!(
                !line.contains("continue-on-error"),
                "the `{job}` job can succeed although a step failed: {line}"
            );
        }
    }
}

#[test]
fn the_results_job_needs_each_job_and_gives_the_script_its_result() {
    let results = ci_job("results");
    let needs = format!("needs: [{}]", JOBS.join(", "));
    assert!(results.contains(&needs), "no `{needs}`");
    for job in JOBS {
        let variable = job.to_uppercase();
        let env = format!(" {variable}: ${{{{ needs.{job}.result }}}}");
        assert!(results.contains(&env), "no `{env}`");
        let argument = format!("\"{job}=${variable}\"");
        assert!(results.contains(&argument), "no `{argument}`");
    }
}

#[test]
fn standards_toml_declares_the_suite_gates_with_the_cases_that_the_script_prints() {
    let standards = table("standards.toml");
    let suites = tables(&standards, "suite");
    let [suite] = suites.as_slice() else {
        panic!("standards.toml declares one suite: {suites:?}");
    };
    assert_eq!(string(suite, "name"), "gates");
    assert_eq!(strings(suite, "groups"), BTreeSet::from(["testing".into()]));
    assert_eq!(
        strings(suite, "cases"),
        GATES.iter().map(|case| (*case).to_owned()).collect()
    );
}

#[test]
fn every_index_names_the_same_commit_of_crumbkit_standards() {
    let standards = table("standards.toml");
    let commits: BTreeSet<String> = tables(&standards, "adopt")
        .into_iter()
        .map(|adopt| string(&table(string(adopt, "index")), "groups_commit").to_owned())
        .collect();
    assert_eq!(
        commits.len(),
        1,
        "trew names the standards commit in the report only when every index names the same \
         one: {commits:?}"
    );
}

#[test]
fn the_standards_job_gates_each_pull_request_and_compliance_calls_the_same_trew_v0_5_0() {
    let call = "uses: crumbkit/trew/.github/workflows/compliance.yml@725528da81a527b19b0bca7a61ceaf28d1b570da";
    let standards = ci_job("standards");
    assert!(
        standards.contains("    if: github.event_name == 'pull_request'"),
        "the `standards` job runs on pull requests: {standards}"
    );
    assert!(
        standards.contains(call),
        "the `standards` job calls trew's compliance.yml at v0.5.0: {standards}"
    );
    assert!(
        standards.contains("      gate: true"),
        "the `standards` job fails when a rule fails: {standards}"
    );
    let compliance = ci_job("compliance");
    assert!(
        compliance.contains(call),
        "the `compliance` job calls trew's compliance.yml at v0.5.0: {compliance}"
    );
}

#[test]
fn repo_standards_toml_binds_repo_1_to_agents_md_with_no_exception() {
    let map = table("repo-standards.toml");
    assert_eq!(string(&map, "schema"), "repo-standards/adoption/v1");
    let bindings = tables(&map, "binding");
    let [binding] = bindings.as_slice() else {
        panic!("repo-standards.toml binds one rule: {bindings:?}");
    };
    assert_eq!(string(binding, "rule"), "REPO-1");
    assert_eq!(
        strings(binding, "owners"),
        BTreeSet::from(["AGENTS.md".to_owned()])
    );
    assert!(
        tables(&map, "exception").is_empty(),
        "REPO-1 holds every AGENTS.md to its limit"
    );
}

/// Runs scripts/compliance-results.sh with `args`.
#[expect(
    clippy::disallowed_methods,
    reason = "the test runs the script as CI's results job does"
)]
fn script(args: &[&str]) -> Output {
    Command::new("sh")
        .arg(root().join("scripts/compliance-results.sh"))
        .args(args)
        .env_clear()
        .output()
        .expect("sh starts")
}

/// Returns the results document that the script prints for `args`.
fn results(args: &[&str]) -> serde_json::Value {
    let output = script(args);
    assert!(output.status.success(), "{output:?}");
    serde_json::from_slice(&output.stdout).expect("the script prints JSON")
}

/// Returns the entries of `document`, one for each rule.
fn entries(document: &serde_json::Value) -> Vec<serde_json::Value> {
    assert_eq!(document["schema"], "trew/results/v1");
    document["rules"].as_array().expect("a rules array").clone()
}

/// Returns the script's arguments that give `job` the result `result` and
/// every other job `others`.
fn job_results(job: &str, result: &str, others: &str) -> Vec<String> {
    JOBS.iter()
        .map(|name| format!("{name}={}", if *name == job { result } else { others }))
        .collect()
}

/// Returns the entries that the script prints when `job` has the result
/// `result` and every other job `others`.
fn entries_for(job: &str, result: &str, others: &str) -> Vec<serde_json::Value> {
    let args = job_results(job, result, others);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    entries(&results(&args))
}

/// Returns each id that the script prints with the jobs whose results it
/// takes, in the order printed: the rules, then the cases of the suite
/// `gates`.
fn judged() -> Vec<(String, Vec<&'static str>)> {
    let rules = JOB_RULES
        .iter()
        .map(|(rule, jobs)| ((*rule).to_owned(), jobs.to_vec()));
    let cases = GATES
        .iter()
        .map(|case| (format!("gates/{case}"), vec![*case]));
    rules.chain(cases).collect()
}

#[test]
fn the_script_passes_an_id_only_when_every_job_of_it_passed() {
    for job in JOBS {
        for (result, others) in [("success", "failure"), ("failure", "success")] {
            let entries = entries_for(job, result, others);
            let ids: Vec<&str> = entries
                .iter()
                .map(|entry| entry["id"].as_str().expect("an id"))
                .collect();
            let judged = judged();
            let expected_ids: Vec<&str> = judged.iter().map(|(id, _)| id.as_str()).collect();
            assert_eq!(ids, expected_ids);
            for (entry, (id, judges)) in entries.iter().zip(&judged) {
                let passed = judges
                    .iter()
                    .all(|judge| (if *judge == job { result } else { others }) == "success");
                let expected = if passed { "pass" } else { "fail" };
                assert_eq!(entry["result"], expected, "{job}={result}: {id}");
            }
        }
    }
}

#[test]
fn the_script_marks_each_id_not_run_when_one_of_its_jobs_did_not_finish() {
    for unfinished in JOBS {
        for result in ["skipped", "cancelled"] {
            let entries = entries_for(unfinished, result, "success");
            for (entry, (_, judges)) in entries.iter().zip(judged()) {
                if judges.contains(&unfinished) {
                    assert_eq!(entry["result"], "not_run", "{unfinished}={result}: {entry}");
                    assert_eq!(
                        entry["code"],
                        format!("flare::lanes::{result}"),
                        "{unfinished}={result}: {entry}"
                    );
                } else {
                    assert_eq!(entry["result"], "pass", "{unfinished}={result}: {entry}");
                }
            }
        }
    }
}

#[test]
fn a_failed_job_fails_proc_1_when_its_other_job_did_not_finish() {
    for (failed, unfinished) in [("lane", "flare"), ("flare", "lane")] {
        for result in ["skipped", "cancelled"] {
            let args: Vec<String> = JOBS
                .iter()
                .map(|job| {
                    let given = if *job == failed {
                        "failure"
                    } else if *job == unfinished {
                        result
                    } else {
                        "success"
                    };
                    format!("{job}={given}")
                })
                .collect();
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let entries = entries(&results(&args));
            let entry = entries
                .iter()
                .find(|entry| entry["id"] == "rust-standards/PROC-1")
                .expect("the script prints PROC-1");
            assert_eq!(entry["result"], "fail", "{args:?}: {entry}");
        }
    }
}

/// Checks that the script refuses `args`: it exits with 2, says why on
/// standard error and prints nothing on standard output.
fn assert_refused(args: &[String]) {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let output = script(&args);
    assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
    assert!(output.stdout.is_empty(), "{args:?}: {output:?}");
    assert!(!output.stderr.is_empty(), "{args:?}: {output:?}");
}

#[test]
fn the_script_refuses_a_missing_repeated_or_unknown_job_and_admits_each_job_once() {
    let all = job_results("lane", "success", "success");
    assert_refused(&[]);
    for (at, job) in JOBS.iter().enumerate() {
        let mut missing = all.clone();
        missing.remove(at);
        assert_refused(&missing);
        let mut repeated = all.clone();
        repeated.push(format!("{job}=success"));
        assert_refused(&repeated);
        for wrong in [format!("{job}=done"), format!("{job}="), (*job).to_owned()] {
            let mut args = all.clone();
            args[at] = wrong;
            assert_refused(&args);
        }
    }
    for unknown in ["advisories=success", "=success", "lane flare=success"] {
        let mut args = all.clone();
        args.push(unknown.to_owned());
        assert_refused(&args);
    }
    let mut reversed = all.clone();
    reversed.reverse();
    for args in [all, reversed] {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = script(&args);
        assert_eq!(output.status.code(), Some(0), "{args:?}: {output:?}");
    }
}
