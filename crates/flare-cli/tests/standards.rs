//! The checks that flare's standards.toml adopts the Rust standards and the
//! rules of crumbkit's standard for each crumbkit crate flare uses, that
//! scripts/compliance-results.sh gives each rule that a CI job checks, and
//! each case of the suite `gates`, its job's result, that each of those jobs
//! runs in every run that reports, that the `skill` job runs the skill
//! check that KIT-SKILL-1 names, and that the `file-size` job runs the
//! REPO-12 check at the commit that the repo-standards index names.
#![cfg(test)]
#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "BASE-5: test code"))]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Each rule that CI judges, with every job that runs one of its checks, in
/// the order the script prints them. The shared lane's clippy and tests
/// judge every adopted rule of crumbkit's standard but KIT-SKILL-1, whose
/// check is the `skill` job, and KIT-1, KIT-3 and KIT-USE-1, which a review
/// in standards.toml judges instead. The shared lane's clippy, deny and tests
/// judge the Rust standards' rules too, the `ui` job's Biome lint and tests
/// judge typescript-standards' BASE-7, and the `file-size` job judges
/// repo-standards' REPO-12.
const JOB_RULES: [(&str, &[&str]); 26] = [
    ("crumbkit/KIT-2", &["lane"]),
    ("crumbkit/KIT-4", &["lane"]),
    ("crumbkit/KIT-5", &["lane"]),
    ("crumbkit/KIT-6", &["lane"]),
    ("crumbkit/KIT-7", &["lane"]),
    ("crumbkit/KIT-8", &["lane"]),
    ("crumbkit/KIT-9", &["lane"]),
    ("crumbkit/KIT-DUR-1", &["lane"]),
    ("crumbkit/KIT-DUR-2", &["lane"]),
    ("crumbkit/KIT-PROC-1", &["lane"]),
    ("crumbkit/KIT-USE-2", &["lane"]),
    ("rust-standards/DUR-1", &["lane"]),
    ("rust-standards/DUR-4", &["lane"]),
    ("rust-standards/SVC-1", &["lane"]),
    ("rust-standards/SVC-12", &["lane"]),
    ("rust-standards/PROC-1", &["lane"]),
    ("rust-standards/BASE-24", &["lane"]),
    ("rust-standards/BASE-5", &["lane"]),
    ("rust-standards/BASE-21", &["lane"]),
    ("rust-standards/BASE-50", &["lane"]),
    ("rust-standards/SVC-2", &["lane"]),
    ("rust-standards/SVC-4", &["lane"]),
    ("rust-standards/SVC-5", &["lane"]),
    ("crumbkit/KIT-SKILL-1", &["skill"]),
    ("typescript-standards/BASE-7", &["ui"]),
    ("repo-standards/REPO-12", &["file-size"]),
];

/// The rule bound in rust-standards.toml that `trew report` judges by the
/// version pin in its index.
const PINNED_RULE: &str = "rust-standards/BASE-58";

/// The rule bound in ui/typescript-standards.toml that `trew report` judges
/// by the version pin in its index, which it reads as ui/.node-version.
const PINNED_TYPESCRIPT_RULE: &str = "typescript-standards/BASE-35";

/// The cases of the suite `gates`, in the order the script prints them. Each
/// is the job of ci.yml with that name, and the ruleset of main requires all
/// of them.
const GATES: [&str; 5] = ["lane", "flare", "reading", "ui", "hosted"];

/// The jobs whose results the script takes, in the order CI passes them:
/// the cases of the suite `gates`, and the `skill` and `file-size` jobs,
/// which are not required.
const JOBS: [&str; 7] = [
    "lane",
    "flare",
    "reading",
    "ui",
    "hosted",
    "skill",
    "file-size",
];

/// The condition of the `file-size` job. crumbkit/standards' file-size.yml
/// fails a run on a ref other than main that is not a pull request, so the
/// job skips one; the `results` job runs on main alone, so the job runs in
/// every run that reports.
const FILE_SIZE_IF: &str =
    "    if: github.event_name == 'pull_request' || github.ref == 'refs/heads/main'";

/// Each profile of crumbkit 0.9.5 with the prefix of its rule ids. The
/// `crumbkit` profile's ids are `KIT-<number>`, so it comes last.
const PROFILES: [(&str, &str); 5] = [
    ("crumbkit-durable", "KIT-DUR-"),
    ("crumbkit-process", "KIT-PROC-"),
    ("crumbkit-skills", "KIT-SKILL-"),
    ("crumbkit-usage", "KIT-USE-"),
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
        .unwrap_or_else(|| panic!("{rule} belongs to no profile of crumbkit 0.9.5"))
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
    assert_eq!(string(version, "version"), "0.9.5");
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
/// crumbkit-test needs none.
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
fn each_bound_rust_rule_is_judged_once() {
    let map = table("rust-standards.toml");
    let bound: BTreeSet<String> = tables(&map, "binding")
        .into_iter()
        .map(|binding| format!("rust-standards/{}", string(binding, "rule")))
        .collect();
    let mut covered = job_rules("rust-standards");
    for rule in reviewed_rules()
        .into_iter()
        .filter(|rule| rule.starts_with("rust-standards/"))
        .chain([PINNED_RULE.to_owned()])
    {
        assert!(covered.insert(rule.clone()), "{rule} is judged twice");
    }
    assert_eq!(covered, bound);
}

#[test]
fn each_bound_typescript_rule_is_judged_once() {
    let map = table("ui/typescript-standards.toml");
    let bound: BTreeSet<String> = tables(&map, "binding")
        .into_iter()
        .map(|binding| format!("typescript-standards/{}", string(binding, "rule")))
        .collect();
    let mut covered = job_rules("typescript-standards");
    assert!(
        covered.insert(PINNED_TYPESCRIPT_RULE.to_owned()),
        "{PINNED_TYPESCRIPT_RULE} is judged twice"
    );
    assert_eq!(covered, bound);
}

#[test]
fn the_lane_job_calls_the_shared_lane_and_the_flare_job_runs_the_serve_tests() {
    let commit = string(map_standards(&table("rust-standards.toml")), "commit").to_owned();
    assert!(
        ci_job("lane").contains(&format!(
            "uses: crumbkit/rust-standards/.github/workflows/rust-lane.yml@{commit}\n"
        )),
        "the `lane` job calls the shared lane, which runs clippy, deny and the tests, at the \
         commit {commit} that rust-standards.toml's standards.commit names (adoption.md)"
    );
    assert!(
        ci_job("flare").contains("-E 'binary_id(flare-cli::serve)'"),
        "the `flare` job runs the serve tests, which the lane leaves out"
    );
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
fn the_skill_job_installs_the_cargo_crumbkit_of_the_crumbkit_release_that_the_map_adopts() {
    let map = table("crumbkit-standards.toml");
    let version = string(map_standards(&map), "version");
    let install = format!("run: cargo install cargo-crumbkit --version {version} --locked");
    assert!(
        ci_job("skill").contains(&install),
        "the `skill` job installs cargo-crumbkit {version}, the release that \
         crumbkit-standards.toml adopts: no `{install}`"
    );
}

#[test]
fn each_job_whose_result_the_script_takes_runs_in_every_run_and_hides_no_failure() {
    for job in JOBS {
        for line in ci_job(job).lines() {
            assert!(
                !line.starts_with("    if:") || (job == "file-size" && line == FILE_SIZE_IF),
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
        let variable = job.to_uppercase().replace('-', "_");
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
fn the_standards_job_gates_each_pull_request_and_compliance_calls_the_same_trew_v0_9_0() {
    let call = "uses: crumbkit/trew/.github/workflows/compliance.yml@16e6aa0a8a2824a3da36bc54a9dad624fff3eac2";
    let standards = ci_job("standards");
    assert!(
        standards.contains("    if: github.event_name == 'pull_request'"),
        "the `standards` job runs on pull requests: {standards}"
    );
    assert!(
        standards.contains(call),
        "the `standards` job calls trew's compliance.yml at v0.9.0: {standards}"
    );
    assert!(
        standards.contains("      gate: true"),
        "the `standards` job fails when a rule fails: {standards}"
    );
    let compliance = ci_job("compliance");
    assert!(
        compliance.contains(call),
        "the `compliance` job calls trew's compliance.yml at v0.9.0: {compliance}"
    );
}

#[test]
fn repo_standards_toml_binds_repo_1_and_repo_12_with_no_exception() {
    let map = table("repo-standards.toml");
    assert_eq!(string(&map, "schema"), "repo-standards/adoption/v1");
    let bindings = tables(&map, "binding");
    let [repo_1, repo_12] = bindings.as_slice() else {
        panic!("repo-standards.toml binds two rules: {bindings:?}");
    };
    assert_eq!(string(repo_1, "rule"), "REPO-1");
    assert_eq!(
        strings(repo_1, "owners"),
        BTreeSet::from(["AGENTS.md".to_owned()])
    );
    assert_eq!(string(repo_12, "rule"), "REPO-12");
    assert_eq!(
        strings(repo_12, "owners"),
        BTreeSet::from([
            ".github/workflows/ci.yml".to_owned(),
            "every source file".to_owned()
        ])
    );
    assert!(
        tables(&map, "exception").is_empty(),
        "REPO-1 holds every AGENTS.md to its limit, and REPO-12 every source file to 400 lines"
    );
}

#[test]
fn the_file_size_job_calls_file_size_yml_at_the_commit_that_the_index_names() {
    let index = table("standards/repo-standards.toml");
    let rules = index
        .get("rules")
        .and_then(toml::Value::as_table)
        .expect("the index lists its rules under [rules]");
    assert!(
        rules.contains_key("REPO-12"),
        "the index's commit of crumbkit/standards holds REPO-12"
    );
    let call = format!(
        "uses: crumbkit/standards/.github/workflows/file-size.yml@{}",
        string(&index, "commit")
    );
    let file_size = ci_job("file-size");
    assert!(
        file_size.contains(&call),
        "the `file-size` job calls file-size.yml at the commit that \
         standards/repo-standards.toml names, so the workflow and the \
         bin/file-size it downloads move together: no `{call}`"
    );
    assert!(
        file_size.lines().any(|line| line == FILE_SIZE_IF),
        "the `file-size` job runs on each pull request and in each run on main: {file_size}"
    );
}

/// Runs scripts/compliance-results.sh with `args`.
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

/// The method of `secrecy::ExposeSecret` that reads a secret's value. Rule
/// BASE-24 allows a call of it only in the files that its binding in
/// rust-standards.toml lists as owners, and in test files.
const EXPOSE_SECRET: &str = "expose_secret";

/// Returns the path of `path` relative to the repository root, with `/`
/// between its parts.
fn relative(path: &Path) -> String {
    path.strip_prefix(root())
        .expect("the file is in the repository")
        .to_string_lossy()
        .replace('\\', "/")
}

/// Returns every `.rs` file under `directory`.
fn rust_files(directory: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let entries = std::fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("{} is readable: {error}", directory.display()));
    for entry in entries {
        let path = entry.expect("a directory entry is readable").path();
        if path.is_dir() {
            files.extend(rust_files(&path));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    files
}

/// Whether BASE-24's rule for tests covers the file at `relative`: a file
/// under a `tests/` folder or named `tests.rs`. A test's secrets are
/// stand-ins that the test makes for its own run, so a test may read them
/// back.
fn is_a_test_file(relative: &str) -> bool {
    relative
        .split('/')
        .any(|part| part == "tests" || part == "tests.rs")
}

/// Whether `text` calls `expose_secret` on a line that is not a comment.
///
/// This reads text and resolves nothing, as the BASE-24 binding's checks
/// say. It skips a line whose first characters other than spaces are `//`,
/// so it misses a call written after a `//` comment on the same line, and
/// it counts a mention in a string or a `/* */` comment as a call. It sees
/// `expose_secret_mut` as a call, because that name holds `expose_secret`.
/// It sees no read of a secret through another name: a macro that another
/// file defines, a glob or renamed import used without the method name, or
/// an owner's function that hands the value out to its caller.
fn calls_expose_secret(text: &str) -> bool {
    text.lines()
        .any(|line| !line.trim_start().starts_with("//") && line.contains(EXPOSE_SECRET))
}

/// Returns every `.rs` file under crates/ that calls `expose_secret` and
/// that the rule for tests does not cover, relative to the repository root.
fn files_that_call_expose_secret() -> BTreeSet<String> {
    rust_files(&root().join("crates"))
        .into_iter()
        .map(|path| (relative(&path), path))
        .filter(|(relative, _)| !is_a_test_file(relative))
        .filter(|(_, path)| {
            let text = std::fs::read_to_string(path)
                .unwrap_or_else(|error| panic!("{} is readable: {error}", path.display()));
            calls_expose_secret(&text)
        })
        .map(|(relative, _)| relative)
        .collect()
}

/// Returns the owners of the BASE-24 binding in rust-standards.toml.
fn base_24_owners() -> BTreeSet<String> {
    let map = table("rust-standards.toml");
    let binding = tables(&map, "binding")
        .into_iter()
        .find(|binding| string(binding, "rule") == "BASE-24")
        .expect("rust-standards.toml binds BASE-24");
    strings(binding, "owners")
}

/// Returns each file in `callers` that `owners` does not list.
fn unlisted(callers: &BTreeSet<String>, owners: &BTreeSet<String>) -> Vec<String> {
    callers.difference(owners).cloned().collect()
}

#[test]
fn every_expose_secret_call_outside_tests_is_in_a_listed_owner() {
    let unlisted = unlisted(&files_that_call_expose_secret(), &base_24_owners());

    assert!(
        unlisted.is_empty(),
        "BASE-24: these files call expose_secret and are not owners of the BASE-24 binding in \
         rust-standards.toml: {unlisted:?}. Read the secret through a file that the binding \
         lists, or add the file to its owners and say in the binding's note why it reads the \
         secret's value"
    );
}

#[test]
fn every_listed_owner_still_calls_expose_secret() {
    let owners = base_24_owners();
    let idle = unlisted(&owners, &files_that_call_expose_secret());

    assert!(
        idle.is_empty(),
        "BASE-24: these owners of the BASE-24 binding in rust-standards.toml call no \
         expose_secret outside a comment, or are test files that the rule for tests covers: \
         {idle:?}. Remove them from the binding's owners and from its note"
    );
}

#[test]
fn an_owner_list_that_names_a_file_with_no_call_leaves_that_file_over() {
    let callers = BTreeSet::from(["crates/a/src/reads.rs".to_owned()]);
    let owners = BTreeSet::from([
        "crates/a/src/reads.rs".to_owned(),
        "crates/a/src/gone.rs".to_owned(),
    ]);

    assert_eq!(unlisted(&owners, &callers), ["crates/a/src/gone.rs"]);
    assert_eq!(unlisted(&callers, &owners), Vec::<String>::new());
}

#[test]
fn a_call_in_a_comment_is_no_call_and_a_test_file_is_one_under_tests_or_named_tests_rs() {
    assert!(!calls_expose_secret(
        "    // value.expose_secret()\n/// expose_secret\n"
    ));
    assert!(calls_expose_secret("let token = secret.expose_secret();\n"));
    assert!(is_a_test_file("crates/a/tests/support/fake.rs"));
    assert!(is_a_test_file("crates/a/src/seal/tests.rs"));
    assert!(is_a_test_file("crates/a/src/images/tests/png.rs"));
    assert!(!is_a_test_file("crates/a/src/seal.rs"));
    assert!(!is_a_test_file("crates/a/src/contests.rs"));
}

/// Returns the file that declares the module at `module`, a path under a
/// crate's src/ folder without its `.rs`, such as `crates/a/src/seal` for
/// `seal/tests.rs`: `seal.rs`, `seal/mod.rs`, or for the crate root
/// `lib.rs` or `main.rs`.
fn declaring_file(module: &str) -> PathBuf {
    let candidates = if module.ends_with("/src") {
        vec![format!("{module}/lib.rs"), format!("{module}/main.rs")]
    } else {
        vec![format!("{module}.rs"), format!("{module}/mod.rs")]
    };
    candidates
        .iter()
        .map(|candidate| root().join(candidate))
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("a file declares the module {module}: {candidates:?}"))
}

/// Whether the file at `declaring` declares its module `tests` with
/// `#[cfg(test)]` on the line before, the way flare declares every unit
/// test module (rust-7).
fn declares_tests_for_tests_only(declaring: &Path) -> bool {
    let text = std::fs::read_to_string(declaring)
        .unwrap_or_else(|error| panic!("{} is readable: {error}", declaring.display()));
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    lines.windows(2).any(|pair| {
        pair[0] == "#[cfg(test)]"
            && pair[1]
                .strip_suffix("mod tests;")
                .is_some_and(|start| start.is_empty() || start.starts_with("pub"))
    })
}

#[test]
fn every_test_file_under_src_that_calls_expose_secret_is_compiled_only_for_tests() {
    let not_test_only: Vec<String> = rust_files(&root().join("crates"))
        .into_iter()
        .map(|path| relative(&path))
        .filter(|relative| relative.contains("/src/") && is_a_test_file(relative))
        .filter(|relative| calls_expose_secret(&text(relative)))
        .filter(|relative| {
            let (module, _) = relative
                .split_once("/tests/")
                .or_else(|| relative.split_once("/tests.rs"))
                .expect("a test file under src/ is in a tests module");
            !declares_tests_for_tests_only(&declaring_file(module))
        })
        .collect();

    assert!(
        not_test_only.is_empty(),
        "BASE-24: these files call expose_secret under the rule for tests, but their module \
         `tests` is not declared with #[cfg(test)] on the line before: {not_test_only:?}"
    );
}

/// The most lines that BASE-21 allows a production `.rs` file.
const MOST_LINES: usize = 1_000;

/// Whether BASE-21 leaves the file at `relative` without a limit: a file
/// that holds only tests, under `tests/` or named `tests.rs`, or a file
/// under `benches/`.
fn has_no_line_limit(relative: &str) -> bool {
    is_a_test_file(relative) || relative.split('/').any(|part| part == "benches")
}

#[test]
fn every_production_rust_file_has_at_most_1000_lines() {
    let over: Vec<(String, usize)> = rust_files(&root().join("crates"))
        .into_iter()
        .map(|path| relative(&path))
        .filter(|relative| !has_no_line_limit(relative))
        .map(|relative| {
            let lines = text(&relative).lines().count();
            (relative, lines)
        })
        .filter(|(_, lines)| *lines > MOST_LINES)
        .collect();

    assert!(
        over.is_empty(),
        "BASE-21: these production files have more than {MOST_LINES} lines: {over:?}. Split \
         each by responsibility"
    );
}

#[test]
fn a_file_under_benches_or_tests_has_no_line_limit_and_a_source_file_has_one() {
    assert!(has_no_line_limit("crates/a/benches/render.rs"));
    assert!(has_no_line_limit("crates/a/tests/server.rs"));
    assert!(has_no_line_limit("crates/a/src/seal/tests.rs"));
    assert!(!has_no_line_limit("crates/a/src/seal.rs"));
}

/// The call texts that read the clock. `.elapsed(` is the method form of
/// `Instant::elapsed` and `SystemTime::elapsed`.
const CLOCK_READS: [&str; 5] = [
    "Instant::now",
    "SystemTime::now",
    "Timestamp::now",
    "Zoned::now",
    ".elapsed(",
];

/// Whether `text` reads the clock on a line that is not a comment.
///
/// This reads text and resolves nothing, as the BASE-5 binding's checks
/// say: it misses a read through a renamed import, such as
/// `use std::time::Instant as I` and then `I::now()`, a read inside a macro
/// that another crate defines, and a read in a dependency.
fn reads_the_clock(text: &str) -> bool {
    text.lines().any(|line| {
        !line.trim_start().starts_with("//") && CLOCK_READS.iter().any(|read| line.contains(read))
    })
}

/// The calls of each `std::sync` lock type that take, wait on or empty it,
/// which other types share, so each counts only in a file that names its
/// type.
const LOCK_CALLS: [(&str, &[&str]); 3] = [
    ("Mutex", &[".lock()", ".into_inner()"]),
    ("RwLock", &[".read()", ".write()", ".into_inner()"]),
    ("Condvar", &[".wait(", ".wait_timeout(", ".wait_while("]),
];

/// Whether `text` takes a `std::sync` lock or handles a poisoned one on a
/// line that is not a comment.
///
/// A line counts when it names `PoisonError` or `LockResult`, or calls
/// `.clear_poison(`, or calls one of a lock type's [`LOCK_CALLS`] in a file
/// that names that type, with no `.await` after it, which a Tokio lock
/// needs. It reads text and resolves nothing, as the BASE-50 binding's
/// checks say: it misses a lock that a file reaches through another
/// module's field or a type alias with no lock type named in the file, and
/// a call through a renamed import.
fn takes_a_lock(text: &str) -> bool {
    let calls: Vec<&str> = LOCK_CALLS
        .iter()
        .filter(|(lock, _)| text.contains(lock))
        .flat_map(|(_, calls)| calls.iter().copied())
        .collect();
    text.lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .any(|line| {
            ["PoisonError", "LockResult", ".clear_poison("]
                .iter()
                .any(|name| line.contains(name))
                || calls.iter().any(|call| {
                    line.match_indices(call)
                        .any(|(at, _)| !line[at + call.len()..].starts_with(".await"))
                })
        })
}

/// This file, which names every clock read and lock call in its tables and
/// tests, so the BASE-5 and BASE-50 searches leave it out.
const THIS_FILE: &str = "crates/flare-cli/tests/standards.rs";

/// Returns every `.rs` file under crates/ whose text `holds` matches,
/// relative to the repository root. Test files count too: BASE-5 and
/// BASE-50 have no rule for tests, so a test reads the clock and takes a
/// lock through the owner as well.
fn files_where(holds: fn(&str) -> bool) -> BTreeSet<String> {
    rust_files(&root().join("crates"))
        .into_iter()
        .map(|path| relative(&path))
        .filter(|relative| relative != THIS_FILE && holds(&text(relative)))
        .collect()
}

/// Returns the owners of the binding of `rule` in rust-standards.toml.
fn owners_of(rule: &str) -> BTreeSet<String> {
    let map = table("rust-standards.toml");
    let binding = tables(&map, "binding")
        .into_iter()
        .find(|binding| string(binding, "rule") == rule)
        .unwrap_or_else(|| panic!("rust-standards.toml binds {rule}"));
    strings(binding, "owners")
}

#[test]
fn the_base_5_binding_lists_exactly_the_files_that_read_the_clock() {
    assert_eq!(
        files_where(reads_the_clock),
        owners_of("BASE-5"),
        "BASE-5: a file reads the clock and is not the owner that the BASE-5 binding in \
         rust-standards.toml lists, or an owner no longer reads it. Read the time through \
         crumbkit_clock"
    );
}

#[test]
fn the_base_50_binding_lists_exactly_the_files_that_take_a_lock() {
    assert_eq!(
        files_where(takes_a_lock),
        owners_of("BASE-50"),
        "BASE-50: a file takes a std::sync lock and is not the owner that the BASE-50 binding \
         in rust-standards.toml lists, or an owner no longer takes one. Take the lock through \
         flare_core::lock"
    );
}

#[test]
fn a_clock_read_or_a_lock_in_a_comment_counts_for_nothing() {
    assert!(reads_the_clock("let now = Instant::now();\n"));
    assert!(reads_the_clock("let took = started.elapsed();\n"));
    assert!(!reads_the_clock(
        "/// [`Instant::now`] unless a test sets it\n"
    ));
    assert!(takes_a_lock(
        "use std::sync::Mutex;\nlet held = state.lock();\n"
    ));
    assert!(takes_a_lock(
        "held.unwrap_or_else(PoisonError::into_inner)\n"
    ));
    assert!(!takes_a_lock(
        "use tokio::sync::Mutex;\nlet held = gate.lock().await;\n"
    ));
    assert!(!takes_a_lock("read(input.lock(), shown)\n"));
    assert!(!takes_a_lock("// a Mutex whose .lock() is in a comment\n"));
}
