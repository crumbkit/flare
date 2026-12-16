#!/bin/sh
# Turns the results of the CI jobs in `jobs` into flare's results file, a
# trew/results/v1 document on standard output. CI's `results` job runs it
# with each job's result, as GitHub Actions reports it in `needs`:
#
#   sh scripts/compliance-results.sh board=success lane=success \
#     flare=success reading=success ui=success hosted=success skill=success
#
# The shared lane's clippy, deny and tests, in the `lane` job, judge the
# rules in `lane_rules`, and the `skill` job's skill check judges the rule in
# `skill_rules`, so each rule takes its job's result. Both `lane` and `flare`
# check the rule in `lane_and_flare_rules`, so it passes only when both jobs
# did.
# KIT-1 and KIT-3 have no lane check in full, so a review in standards.toml
# judges them. Each job in `gates` is also the case `gates/<job>` of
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
gates="board lane flare reading ui hosted"

# Every job whose result the script takes.
jobs="$gates skill"

# The rules that each job checks, in the order printed. `lane` runs clippy,
# deny and the tests of the default filter, and `flare` runs the serve and
# flare-board tests that PROC-1's binding in rust-standards.toml also names.
lane_rules="crumbkit/KIT-2 crumbkit/KIT-4 crumbkit/KIT-5 crumbkit/KIT-6
  crumbkit/KIT-7 crumbkit/KIT-DUR-1 crumbkit/KIT-DUR-2 crumbkit/KIT-PROC-1
  rust-standards/DUR-1 rust-standards/DUR-4 rust-standards/SVC-1
  rust-standards/SVC-12"
skill_rules="crumbkit/KIT-SKILL-1"
lane_and_flare_rules="rust-standards/PROC-1"

refuse() {
  echo "compliance-results: $1" >&2
  exit 2
}

# A result_<job> inherited from the environment would stand in for a missing
# argument, so only the arguments set them.
for job in $jobs; do
  unset "result_$job"
done

# Stores each job's result in the variable result_<job>. `eval` sees only
# the name of a known job.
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
  if eval "[ -n \"\${result_$job+set}\" ]"; then
    refuse "the job '$job' is given twice"
  fi
  case "$result" in
    success | failure | cancelled | skipped) ;;
    *) refuse "the job '$job' has the result '$result'; a result is success, failure, cancelled or skipped" ;;
  esac
  eval "result_$job=\$result"
done

for job in $jobs; do
  if eval "[ -z \"\${result_$job+set}\" ]"; then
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
    eval "given=\$result_$job"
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
for rule in $lane_and_flare_rules; do
  add "$rule" "lane flare"
done
for job in $gates; do
  add "gates/$job" "$job"
done

printf '{\n  "schema": "trew/results/v1",\n  "rules": [\n%s\n  ]\n}\n' "$entries"
