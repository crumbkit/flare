# Releasing flare

A push of a tag `v<version>` runs the Release workflow,
[.github/workflows/release.yml](../.github/workflows/release.yml). The
workflow builds `flare` for macOS on Apple silicon and for Linux on arm64 and
x86_64, and attaches `flare-<version>-<target>.tar.gz` for each target and a
`SHA256SUMS` file to the tag's GitHub release. The crumbkit Homebrew tap
reads the latest release of each public crumbkit repository on a schedule,
and writes `Formula/flare.rb` from these files.

## Installing flare

A colleague installs flare with Homebrew on macOS or Linux:

```sh
brew install crumbkit/tap/flare
flare --version
```

`brew upgrade flare` installs a later release. The tap writes the new
formula on its next scheduled run, which can be many hours after the release
appears. Running the tap's Update formulas workflow by hand writes it at
once.

The Linux binaries are built in Amazon Linux 2023 and need glibc 2.34 or
later, so they start on Amazon Linux 2023, Debian 12, Ubuntu 22.04 and later
releases of each. The `build` job fails when a Linux binary needs a newer
glibc, and it starts each archived Linux program in Amazon Linux 2023.
There is no build for Intel Macs or Windows. On Linux, `flare login` refuses
with `flare::keychain::unavailable` before it opens the browser, unless
`FLARE_KEYCHAIN` names a program that stores the token, because Linux has no
macOS Keychain. A token command, which [sign-in.md](sign-in.md) describes,
needs neither.

## Cutting a release

Only the owner cuts a release.

1. Land a pull request that sets the workspace version in Cargo.toml,
   updates Cargo.lock with `cargo update --workspace` so that it records the
   new version, and moves CHANGELOG.md's Unreleased entries under that
   version. Every build runs with `--locked`, so a pull request that changes
   Cargo.toml without Cargo.lock fails CI. The version has no pre-release
   part such as `-rc.1`, because the `version` job refuses one. The same
   pull request runs
   `RELEASED_SHAPES=freeze cargo test -p flare-cli --test conventions released`
   and commits the files it changes under crates/flare-cli/tests/, so
   tests/released/ holds the document shapes that the new version publishes.
   It also copies the API schema to the released copy and empties the list
   of agreed breaks:

   ```sh
   cp schema/flare-api.schema.json schema/released/flare-api.schema.json
   printf '{\n  "breaks": []\n}\n' > schema/released/breaks.json
   ```

   The test in crates/flare-contract/tests/released/ then compares each
   later pull request with the schema that this version publishes. Until
   the next release, a dated entry in schema/released/breaks.json, with the
   break's place `at` and a reason, admits one intended break. Some changes that
   leave the wire unchanged also need an entry, because the test compares
   `$ref` names and limits exactly: a renamed Rust type, a field moved into
   its own type, and a request number whose type or range widens. Two
   harmless request widenings also need an entry: a request enum that becomes
   a free value, and a request variant or array item that gains a type, such
   as an item of type string that may now be null. Two more changes need an
   entry: a reply field that goes from `Option<T>` to `T`, or a request field
   that goes from `T` to `Option<T>`, where the schema names `T` with a
   `$ref`, such as a struct or an enum, because its schema moves between a
   `$ref` and an `anyOf` of that `$ref` and null; and
   a reply number that narrows, such as `u64` to `u32`, because its `format`
   changes. A failure that says "compare.rs cannot read this" cannot be
   admitted in breaks.json, because the test stops before it reads the
   entries. Such a failure needs compare.rs taught the new shape, or the Rust
   type changed to a shape that compare.rs reads.
2. Run a full audit of the repository. Before the tag, every high or medium
   result of the audit is resolved or recorded as an accepted risk.
3. Tag the merge commit on main:

   ```sh
   git tag -a v<version> <merge commit SHA> -m 'flare <version>'
   git push origin v<version>
   ```

4. Watch the Release run in the repository's Actions tab. The release
   appears when every job passes.

## When a release run fails

A re-run of a job builds the same tagged commit with the release.yml that the
tag holds. A re-run therefore fixes only a failure that a second attempt can
pass, and a fix on main reaches a release only through a new tag. Only the
`release` job publishes, and it starts after every other job has passed. A
failure in another job therefore publishes nothing, and the same version can
be released later. Each failure below takes one of three recoveries.

- **Re-run the failed jobs** from the run's page in the Actions tab. GitHub
  allows this for 30 days after the run first started. The jobs that passed
  do not run again, and the re-run takes the files that they made.
- **Start a new run for the same tag**. It builds every file of the tagged
  commit again, with main's release.yml:

  ```sh
  gh workflow run release.yml -R crumbkit/flare -f tag=v<version>
  ```

- **Retag**: delete the tag, merge the fix to main, and tag the new merge
  commit as in step 3. Delete the tag on GitHub and in your clone:

  ```sh
  git push origin :refs/tags/v<version>
  git tag -d v<version>
  ```

Delete and retag a version only while it has no published release. Once a
release for the version is published, the tap may already have written its
formula and colleagues may have installed it, so land a pull request that
raises the version and tag that version.

| Failure | No release exists? | Recovery |
| --- | --- | --- |
| A job was cancelled because no runner picked it up, or a download or the GitHub API failed for a moment | Yes | Re-run the failed jobs |
| The `version` job refuses the tag: it differs from Cargo.toml, the version has a `-`, or the tagged commit is not on main | Yes | Retag |
| The `advisories` job finds an advisory. Update the dependency. When no fixed version exists and the advisory does not affect flare, record an ignore with the reason and a review date: in deny.toml for a Rust crate, and under `auditConfig.ignoreGhsas` in ui/pnpm-workspace.yaml for an npm package | Yes | Retag |
| The `scripts` job fails because `pnpm install` refuses the lockfile or `pnpm run build` fails | Yes | Retag |
| A `build` job fails to build, the binary does not print `flare <version>`, or the archived program lacks a browser script | Yes | Retag |
| A `build` job cannot pull the Amazon Linux 2023 image or install its packages with dnf | Yes | Re-run the failed jobs |
| The `glibc floor` step says a Linux binary needs a glibc above 2.34, because a dependency calls a newer glibc function | Yes | Pin the dependency or remove the call on main, then retag |
| The `start in Amazon Linux 2023` step fails because the archived program does not start or prints another version | Yes | Find the cause in the job's log, fix it on main, then retag |
| A `build` job reports that the browser scripts differ from the ones that the `scripts` job built | Yes | Find out what changed them, as described below, then start a new run |
| The `browser` job fails before its test starts, because a package, a browser or a container image could not be downloaded | Yes | Re-run the failed jobs |
| The `browser` job's test fails | Yes | Find the cause in the job's log, as described below. Retag when flare or the test is at fault |
| The `browser` job reports that an archive's checksum did not match, or the `formula` or `release` job that the archives differ from the ones that the `build` jobs made | Yes | Find out what changed them, as described below, then start a new run |
| The `formula` job fails because the tap's `scripts/formula` refuses the archive names | Yes | Retag, after the archive names in release.yml are fixed |
| The `release` job's `check the draft` step finds that the draft holds other files than the run built, or that an archive does not match SHA256SUMS | No, a draft exists and stays unpublished | Start a new run for the same tag |
| The `release` job was cancelled before it started, because a third run for the same tag was started while it waited | Yes, or a draft from the running job | Wait for the running job to end, then start a new run if the tag still has no published release |
| The `release` job fails for a reason that no other row names | See below | Re-run the failed jobs |
| The `release` job refuses the tag because its release is already published | No, the release is published | Raise the version and tag it |
| The `release` job cannot read whether the tag has a release, because the token, a rate limit, the network or GitHub failed | Unchanged: the job writes nothing | Re-run the failed jobs once GitHub answers |

An npm fix can be younger than 7 days. `minimumReleaseAge` in
ui/pnpm-workspace.yaml makes pnpm refuse such a version, both when you add it
and when CI installs it from the lockfile, and pnpm's error gives the time of
its publication. Wait until the version is 7 days old, then update to it and
retag. Do not shorten the wait or list the version as an exception, because
the wait keeps out a release that is withdrawn soon after its publication.
Wait until an npm fix is 7 days old before updating and retagging. If the fix
cannot wait, ask a project maintainer how to proceed.

When the `browser` job's test fails, its log holds the failed step, the
`flare serve` log, and the safe-to-publish parts of both stand-in stores'
logs. The `scripts/stand-in-logs.sh` script prints those parts in this job and
in CI's `hosted` job.
When they show a fault in flare or in the test, fix it on main and
retag. When they show that a stand-in store failed, re-run the failed jobs.
When they show no cause, open an issue that links to the run before you re-run
the failed jobs, so that the evidence is not lost.

The `scripts` and `build` jobs record the checksum of each file they make, and
each later job compares the files it downloads. A difference means that
something replaced or damaged a file during the run, so nothing is published.
Look in the run's jobs for the one that uploaded a file of the same name. A
re-run of the failed job can download the same changed file and fail again,
while a new run makes every file again. When a new run fails in the same way,
fix the workflow on main and retag.

The `version` job's ancestry check catches a tag placed on a commit that is
not on main, such as a branch commit tagged by mistake. The check runs from
the release.yml that the tag holds, so a person with write access who tags a
commit whose release.yml drops the check still publishes that commit. The
repository has no tag ruleset that limits who creates `v*` tags, so nothing
stops such a deliberate bypass.

The `release` job creates a draft release with the files, or replaces the
files of a draft that an earlier run left. It then downloads the draft's
files, and publishes the draft only when their names are exactly the files
the run built and every archive matches the run's SHA256SUMS. Otherwise the
job fails with a message that ends `so it stays a draft`, and the recovery is
a new run for the same tag, which builds every file again. When an upload
fails, gh deletes a draft it has just created, so no release exists. When the
job is stopped before it publishes, by its 10-minute timeout or a cancel, the
draft stays. The tap reads only published releases, so it ignores the draft
and keeps the older formula. A re-run of the `release` job finds the draft,
replaces its files, checks them and publishes it.

Only one `release` job runs at a time for a tag, because the job has a
concurrency group named for the tag. A second run's `release` job waits in
the Actions tab until the first one ends, and then finds the first one's
release. GitHub keeps only one waiting job per group, so when a third run for
the same tag reaches its `release` job, GitHub cancels the job that was
waiting before it starts. A running `release` job is never cancelled this
way.

The `release` job replaces files only on a draft. A manual run, or a re-run
of the `release` job, on a tag whose release is already published fails with
`the release v<version> is already published, and a published release keeps
its archives; raise the version in Cargo.toml and tag the new version`, and
leaves the release, its archives and SHA256SUMS untouched. The rebuilt
archives would differ from the published ones, so the tap's formula and every
installed copy would stop matching the release. The recovery is a new
version: land a pull request that raises the version and tag that version.

The `release` job first asks gh whether the tag has a release. When gh
answers `release not found`, the job creates the release. When the read fails
for any other reason, the job prints gh's error and `could not read whether
v<version> has a release, so the job made no release; re-run the failed jobs
once GitHub answers`, and fails before it creates, uploads or publishes
anything, so a draft left by an earlier run stays the tag's only release. The
recovery is to re-run the failed jobs.

A pull request that changes the workflow, and a manual run with no tag, run
every job except `release`, so they build the archives and run the tap check
without publishing anything.
