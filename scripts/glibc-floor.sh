#!/bin/sh
# Prints the highest glibc symbol version that a Linux binary needs, and
# fails when that version is above a floor. release.yml's `build` job runs it
# on each Linux binary, with the floor that docs/releasing.md names:
#
#   sh scripts/glibc-floor.sh target/<target>/release/flare 2.34
#
# It reads the binary's dynamic symbols with `objdump -T` and takes every
# version of the form GLIBC_<major>.<minor> or GLIBC_<major>.<minor>.<patch>,
# so GLIBC_PRIVATE and the versions of other libraries, such as GLIBCXX_3.4,
# do not count. Versions compare by number, so 2.10 is above 2.4. It exits 1
# when the highest version is above the floor, when objdump fails, and when
# the binary names no glibc version, because a Linux program that links
# glibc always names one. The tests in crates/flare-cli/tests/release.rs run
# it against a fake objdump.
set -eu

if [ "$#" -ne 2 ]; then
  echo "usage: sh scripts/glibc-floor.sh <binary> <floor, such as 2.34>" >&2
  exit 2
fi
binary=$1
floor=$2

if ! symbols=$(objdump -T "$binary"); then
  echo "objdump could not read the dynamic symbols of $binary" >&2
  exit 1
fi

printf '%s\n' "$symbols" | awk -v floor="$floor" -v binary="$binary" '
# newer(a, b) is 1 when version a is above version b.
function newer(a, b,    x, y, i) {
  split(a, x, ".")
  split(b, y, ".")
  for (i = 1; i <= 3; i++) {
    if ((x[i] + 0) != (y[i] + 0)) {
      return (x[i] + 0) > (y[i] + 0)
    }
  }
  return 0
}
{
  line = $0
  while (match(line, /GLIBC_[0-9]+\.[0-9]+(\.[0-9]+)?/)) {
    version = substr(line, RSTART + 6, RLENGTH - 6)
    if (highest == "" || newer(version, highest)) {
      highest = version
    }
    line = substr(line, RSTART + RLENGTH)
  }
}
END {
  if (highest == "") {
    printf "%s names no glibc version, so objdump read it wrongly or it is not a Linux program that links glibc\n", binary > "/dev/stderr"
    exit 1
  }
  if (newer(highest, floor)) {
    printf "%s needs GLIBC_%s, which is above the floor of glibc %s\n", binary, highest, floor > "/dev/stderr"
    exit 1
  }
  printf "%s needs GLIBC_%s at most, which is within the floor of glibc %s\n", binary, highest, floor
}'
