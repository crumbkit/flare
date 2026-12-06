# Working on flare

The rules are the Rust standards that
[rust-standards.toml](rust-standards.toml) adopts and the rules of crumbkit's
standard that [crumbkit-standards.toml](crumbkit-standards.toml) adopts. A
change is ready when the steps of the shared lane, crumbkit/rust-standards'
rust-lane.yml at the commit the `lane-commit` decision names, and of the
`flare` job in [.github/workflows/ci.yml](.github/workflows/ci.yml) pass with
`CARGO_BUILD_WARNINGS=deny`. Tests that run the board program read its path
from `FLARE_TEST_BOARD`, and flare-aws's tests read stand-in URLs from
`FLARE_TEST_DYNAMODB` and `FLARE_TEST_S3`. A plain `cargo nextest run` leaves
out the tests that need them, as [.config/nextest.toml](.config/nextest.toml)
says. A full local run sets those variables, passes
`--ignore-default-filter`, and runs hosted_stores alone without
`--all-features`, as the `hosted` job does.

- Write the test first, named as a sentence (BASE-36).
- Give each new dependency a reason in `Cargo.toml` (BASE-23).
- A new implementation of a `flare_core` store or `Authenticator` calls
  every function of the matching suite in `flare_core::contract` from its
  own tests.

## Writing

Docs, comments and commit messages use plain declarative sentences with a
named subject. Avoid "not X but Y", fragments, metaphors and closing
flourishes. A stated limit says what it counts and what happens when it is
hit. Commit messages describe changed behaviour.
