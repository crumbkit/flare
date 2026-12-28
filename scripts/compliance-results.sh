#!/bin/sh
# Turns the results of the CI jobs in `jobs` into flare's results file, a
# trew/results/v1 document on standard output. CI's `results` job runs it
# with each job's result, as GitHub Actions reports it in `needs`:
#
#   sh scripts/compliance-results.sh lane=success flare=success \
#     reading=success ui=success hosted=success skill=success \
#     file-size=success
#
# The shared lane's clippy, deny and tests, in the `lane` job, judge the
# rules in `lane_rules`, the `skill` job's skill check judges the rule in
# `skill_rules`, and the `file-size` job judges the rule in
# `file_size_rules`, so each rule takes its job's result.
# KIT-1, KIT-3 and KIT-USE-1 have no lane check in full, so a review in
# standards.toml judges them. Each job in `gates` is also the case `gates/<job>` of
# standards.toml's suite `gates`, printed after the rules.
# `success` is `pass`, `failure` is `fail`, and `cancelled` and `skipped`
# are `not_run` with the code `flare::lanes::<result>`.
# The script refuses an unknown job, an unknown result, and a job that is
# missing or given twice: it exits with 2, says why on standard error and
# prints nothing on standard output. Every string it prints is fixed, so it
# needs no JSON escaping.
set -eu

# The jobs that are the cases of the suite `gates`, in the order printed.
# The ruleset of main requires each of them.
gates="lane flare reading ui hosted"

# Every job whose result the script takes.
jobs="$gates skill file-size"

# The rules that each job checks, in the order printed. `lane` runs clippy,
# deny and the tests of the default filter, which include the BASE-24 owners
# tests in crates/flare-cli/tests/standards.rs, and the owner and line
# tests of BASE-5, BASE-21 and BASE-50 there.
lane_rules="crumbkit/KIT-2 crumbkit/KIT-4 crumbkit/KIT-5 crumbkit/KIT-6
  crumbkit/KIT-7 crumbkit/KIT-8 crumbkit/KIT-9 crumbkit/KIT-DUR-1
  crumbkit/KIT-DUR-2 crumbkit/KIT-PROC-1 crumbkit/KIT-USE-2
  rust-standards/DUR-1 rust-standards/DUR-4 rust-standards/SVC-1
  rust-standards/SVC-12 rust-standards/PROC-1 rust-standards/BASE-24
  rust-standards/BASE-5 rust-standards/BASE-21 rust-standards/BASE-50
  rust-standards/SVC-2 rust-standards/SVC-4 rust-standards/SVC-5"
skill_rules="crumbkit/KIT-SKILL-1"
# The `ui` job's Biome lint and tests, flare/src/owners.test.ts among them,
# judge typescript-standards' BASE-7.
ui_rules="typescript-standards/BASE-7"
# crumbkit/standards' file-size.yml, in the `file-size` job, judges
# repo-standards' REPO-12: no source file crosses 400 lines or grows while
# over it.
file_size_rules="repo-standards/REPO-12"

refuse() {
  echo "compliance-results: $1" >&2
  exit 2
}

# Prints the name of the variable that holds the result of the job $1:
# result_<job>, with each `-` of the job's name as `_`, because a shell
# variable's name holds no `-`.
slot() {
  echo "result_$1" | tr - _
}

# A result_<job> inherited from the environment would stand in for a missing
# argument, so only the arguments set them.
for job in $jobs; do
  unset "$(slot "$job")"
done

# Stores each job's result in the variable that `slot` names. `eval` sees
# only the variable of a known job.
for argument in "$@"; do
  job="${argument%%=*}"
  result="${argument#*=}"
  known=no
  for name in $jobs; do
    if [ "$job" = "$name" ]; then
      known=yes
    fi
  done
  if [ "$known" = no ]; then
    refuse "the job '$job' judges nothing; the jobs are: $jobs"
  fi
  if eval "[ -n \"\${$(slot "$job")+set}\" ]"; then
    refuse "the job '$job' is given twice"
  fi
  case "$result" in
    success | failure | cancelled | skipped) ;;
    *) refuse "the job '$job' has the result '$result'; a result is success, failure, cancelled or skipped" ;;
  esac
  eval "$(slot "$job")=\$result"
done

for job in $jobs; do
  if eval "[ -z \"\${$(slot "$job")+set}\" ]"; then
    refuse "the job '$job' has no result; give $job=<result>"
  fi
done

entries=""

# Appends the entry of the rule or case $1 that the jobs in $2 judge. It
# passes only when every one of them succeeded. A job that failed decides
# the entry, and then the first one that did not finish.
add() {
  judge=""
  result=success
  for job in $2; do
    eval "given=\$$(slot "$job")"
    case "$given:$result" in
      success:* | *:failure) ;;
      failure:* | *:success)
        judge="$job"
        result="$given"
        ;;
    esac
  done
  case "$result" in
    success) entry="{\"id\": \"$1\", \"result\": \"pass\"}" ;;
    failure) entry="{\"id\": \"$1\", \"result\": \"fail\", \"output\": \"the $judge job failed; its log in this workflow run says why\"}" ;;
    *) entry="{\"id\": \"$1\", \"result\": \"not_run\", \"code\": \"flare::lanes::$result\", \"message\": \"The $judge job was $result, so this run did not judge it.\"}" ;;
  esac
  entries="$entries${entries:+,
}    $entry"
}

for rule in $lane_rules; do
  add "$rule" lane
done
for rule in $skill_rules; do
  add "$rule" skill
done
for rule in $ui_rules; do
  add "$rule" ui
done
for rule in $file_size_rules; do
  add "$rule" file-size
done
for job in $gates; do
  add "gates/$job" "$job"
done

printf '{\n  "schema": "trew/results/v1",\n  "rules": [\n%s\n  ]\n}\n' "$entries"
