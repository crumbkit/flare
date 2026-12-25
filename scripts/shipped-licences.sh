#!/bin/sh
# Fails when a shipped package of the ui workspace has a licence outside the
# list of rule BASE-27 of crumbkit/typescript-standards (profiles/base.md at
# 59d74aa, the commit ui/typescript-standards.toml pins), or no licence. The
# `ui` job of .github/workflows/ci.yml runs it in ui/ on the packages that
# the built pages ship:
#
#   pnpm -r licenses list --prod --json | sh ../scripts/shipped-licences.sh
#
# The step runs under bash with pipefail, so it fails when pnpm fails.
#
# It reads that JSON on standard input: an object whose keys are licences,
# each naming its packages. It fails when the input is empty, is not such an
# object or names no package, since the built pages always ship packages.
# pnpm lists a package without a licence under Unknown, which is not on the
# list. A key of the form (A OR B) passes when
# one of its licences is on the list. The script prints each refused
# package with its versions and licence, and exits 1 when there is one. The
# tests in crates/flare-cli/tests/licences.rs run it on fixtures.
set -eu

allowed='MIT MIT-0 Apache-2.0 BSD-2-Clause BSD-3-Clause ISC 0BSD Zlib Unlicense CC0-1.0 BlueOak-1.0.0'

listing=$(cat)
packages=$(printf '%s' "$listing" | jq 'if type == "object" then [.[][]] | length else error("not an object") end') || packages=
if [ -z "$packages" ] || [ "$packages" -eq 0 ]; then
  echo "the licence listing names no shipped package" >&2
  exit 1
fi

refused=$(printf '%s' "$listing" | jq -r --arg allowed "$allowed" '
  ($allowed | split(" ")) as $ok
  | to_entries[]
  | .key as $licence
  | select(
      $licence | ltrimstr("(") | rtrimstr(")") | split(" OR ")
      | any(.[]; IN($ok[])) | not
    )
  | .value[]
  | "\(.name) \(.versions | join(", ")): \($licence)"
')

if [ -n "$refused" ]; then
  echo "these shipped packages have a licence that BASE-27 does not allow:" >&2
  printf '%s\n' "$refused" >&2
  exit 1
fi
echo "every shipped package has a licence that BASE-27 allows"
