# Changelog

This file records the notable changes to flare. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and flare follows
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- `GET /api/shares/<id>/document` answers one version of a share as the
  reading page shows it: the HTML of a Markdown version, or only the format
  of an uploaded HTML version. It admits the readers that the reading page
  admits, and refuses a version that renders to more than 4 MiB of HTML with
  the new code `flare::documents::too_large` (422). docs/documents.md
  describes it.
- `flare delete <share>` deletes a share you own and everything stored
  under it, through `DELETE /api/shares/<id>`.
- `flare delete <share> --config <path>` lets the site's operator delete
  any owner's share on the stores.
- A share whose delete stopped part way stays unreadable. Its owner
  finishes the delete with the same command, and `flare files sweep`
  finishes a delete that began at least 30 minutes ago.
- `flare files sweep` reports `deletes_finished`, `deletes_failed` and
  `unreadable_marks`.
- The server counts the metric `SharesDeleted`.
- flare-core's `PageName`, `SlotName`, `FieldName` and `PrincipalId`, and
  flare-aws's `Region`, `TableName` and `BucketName`, implement `FromStr`,
  `TryFrom<String>` and `From<Name> for String`, and the three flare-aws
  names implement `Display`. Each name accepts and refuses the same text
  as before, with the same refusal.
- Every other flare type that converts from `&str` also implements
  `FromStr`, so `text.parse()` works on it and gives what `try_from` gives.
- flare-core exports the macro `try_from_str!`, which implements
  `TryFrom<&str>` for a type by calling its `FromStr`.

### Changed

- Flare's web pages write a count of 1,000 or more with a comma, such as
  "1,384 comments", in the comments heading, a too-long comment's reason, a
  response's comment count and the sharing dialog's team and past-recipient
  lines.
- `hosted.brand` counts a null at `name`, `logo`, `logo_dark`, `accent`,
  `links` or a link's `new_tab` as absent, as flare's other sections do. A
  null `label` or `href` is still refused. Three of its refusals now use the
  wording of every other section: an unknown key reads
  ``hosted.brand.colour: unknown field `colour`, expected one of ...``, a
  missing label reads ``hosted.brand.links[0]: missing field `label` ``, and
  a key that must be text reads `hosted.brand.name must be text`.
- The reading page holds the rendered Markdown in `<div class="rendered">`,
  and its comments read an earlier version's text from the document route.
  The page looks the same.
- CI fails a pull request whose API schema breaks the one that the last
  release published, unless `schema/released/breaks.json` admits the break.
- `flare files sweep` asks whether to finish the deletes of shares that
  stopped part way, as well as whether to delete unlisted image files.
- A response link to or from a share that is being deleted is refused as
  not found.
- An S3 put that keeps meeting another put of the same object stops after
  5 sends.
- Each team that flare creates gets an id, which a grant to the team
  records. The grant opens only while the team of that name has that id.
  A team created before this version has no id, and its grants keep
  opening to its members. After a return to 0.1.0, a grant made there to
  a team that has an id shows as `dormant` once this version serves
  again, and grants this version made to such a team open nothing while
  0.1.0 serves. Granting the team again restores access.
  `FlareTeams::new` takes the source of random bits for the ids, and
  flare-core's `DirectoryTeamId` is now `TeamId`, with the old name kept
  as a deprecated alias.
- The reading page takes its clock, its clipboard and its zod setup from
  `@crumbkit/web` 0.1.1. The page looks the same. In a browser that offers
  no clipboard, the Copy button of a code block and of the respond command
  now says `Copy failed`, where before its label did not change.
- The reading page reads the API's replies through zod schemas generated
  from `schema/flare-api.schema.json`. The page looks the same, and it now
  also reads a reply that holds `null` where the schema allows it.
- flare builds on crumbkit 0.10.0. `flare commands list` prints one row
  per group, `flare schemas list` one id per line, and a list that leaves
  rows out ends with a line that names the command printing the rest.
- A table in flare's text leaves out a column that is empty in every row,
  such as `also` in `flare activity`. `--json` still holds the field.
- `flare share`, `flare grant`, `flare revoke`, `flare teams add` and
  `flare teams remove` print `none` in their text when they grant, revoke,
  add or remove nobody. `--json` holds an empty array.
- At a terminal that allows colour, the label of a failure is bold red and
  the commands that flare suggests are bold. Text in a pipe has no colour.
- A token command whose output passes 16 KiB fails with
  `flare::login::token_command_output`, whatever its status. Before, a
  command that exited with a status other than 0, or that a signal ended,
  after its output passed 16 KiB but before flare stopped it, failed with
  `flare::login::token_command_failed`.
- A saved login, labels or cursors file within its limit that is not
  UTF-8 is refused with the reason `it is not UTF-8 text`. A file past its
  limit is always refused with the length reason. Before, one whose bytes
  up to the limit were not UTF-8 text, or whose cut at the limit split a
  character, gave the UTF-8 reason.
- `flare grants`, `flare requests` and `flare comments` take `--limit` and
  `--all`. Their text prints at most 20 rows, and `--json` keeps every row
  the server sends.
- `flare metrics` lists the newest day first, prints every total, and
  takes `--limit` and `--all`, with up to 10,000 rows in `--json`.
- flare's crates read the time through crumbkit-clock. flare-server and
  flare-auth-oidc take its `Clock` trait, whose `now` gives the monotonic
  time and `wall` the wall-clock time. The `flare_core::clock` module is
  removed, and a clock given to `App::with_clock`, `Listeners::serve` or
  a `HostedSignIn` implementation must implement `Debug` and be `'static`.
- While the usage log records a run, a token command and a browser opener
  that flare starts receive a `TRACEPARENT` whose parent is flare's run, in
  the caller's trace when the caller's `TRACEPARENT` is valid. With the
  usage log off, they receive the caller's `TRACEPARENT` unchanged.
- When `flare share` refuses an image before any request, the failure's
  JSON names the image's path in an `image` field.
- flare's tests and CI keep no browser traces and print no test token,
  view token or reply body.
- Every date a reader sees on a flare page shows in the reader's time
  zone; the usage page keeps UTC.
- The sharing dialog marks and names a person or team that a share
  refuses, and draws initials by the rule that the comments use.
- When a team's directory id changes while a grant to it is written, that
  grant answers `flare::teams::not_found` and removes the team's grant
  only while it records the id that grant wrote, so a grant written
  afterwards with the new id stays.
- A config refusal that comes from reading the file names the key path,
  says what the key must be when the value has the wrong type, such as
  `hosted.everyone_signed_in must be true or false`, and repeats no value
  from the file.
- A person at their comment limit on a flare is told to run `flare
  comment-edit`, and the busy, unreadable-log and failed token command
  failures each name one repair.
- `flare` reads at most 80 MiB of a server's answer, Ctrl-C ends the
  program flare started and logs the run as interrupted, and `flare
  schemas show` lists the allowed values of grant, team, share and
  activity fields.
- Sign-in refuses an address that starts with `team:` in any case. A
  stored person id that starts with `team:`, and a grant item of a shape
  flare never writes, read as malformed.

### Fixed

- The sharing dialog keeps a row's "Remove access for …?" question, and a
  removal under way, when it reads the list of grants again after a Share.
  A row being removed stays in its place until a later read, and a person
  shared with again after a removal shows as an ordinary row.
- The config refuses a JSON list where an object belongs: the whole file,
  `hosted`, `oidc`, `proxy`, `client`, `log`, each `admit` rule and each of
  its `emails` and `usernames` entries, and the object forms of
  `hosted.identity`, `hosted.teams` and `hosted.usage`. The refusal names
  the key, such as `oidc.admit must be an object`.

## [0.1.0] - 2026-12-27

The first release.

### Added

- `flare serve` runs a website, behind a TLS proxy, that shares Markdown
  and HTML files with named people. It keeps its data in one DynamoDB
  table and one S3 bucket, which `infra/flare-stores.template.json`
  creates.
- People sign in with an OpenID Connect provider such as Google, or
  through a single sign-on proxy in front of the site. The config admits
  listed addresses or usernames, one domain, or everyone who signs in.
- `flare login <server>` signs in through the browser and keeps a token
  for 90 days in the macOS Keychain, and `flare logout` revokes it. A
  `client` section in the config can name a command that prints a token
  instead.
- docs/custom-cli.md shows how to build a `flare` that signs in to your
  own server by default.
- `flare share <file> --with <people>` shares a Markdown or HTML file,
  and `flare share <file> --update <id>` publishes its next version.
  `flare grant` and `flare revoke` change who can read a file, `flare
  grants` lists them, and `flare show` and `flare shares` read and list
  files.
- A Markdown file carries the images that it shows by a relative path,
  and flare strips their metadata, down to the image data of each frame
  of an animated WebP. flare refuses a WebP laid out in a way the format
  does not allow, and `flare files sweep --yes` deletes stored images
  that no version uses.
- An HTML file runs in a sandboxed frame that a second host, named by
  `hosted.content_origin`, serves.
- `flare share <file> --dry-run` runs the server's checks on a file
  without signing in or sending it.
- `flare share <file> --re <id>` shares a file as a response to another,
  and `flare activity <id>` lists new responses and comments.
- `flare teams` manages named teams, and `--with team:<name>` or
  `--with everyone` shares with a team or with everyone the site admits.
  A site can read its teams from its own directory instead.
- `hosted.creators` says who may share on a site, and `hosted.names`
  gives people short names.
- `flare search '<query>'` finds files by title among those you can
  read.
- A reading page shows a file with its owner and version, coloured code
  and drawn Mermaid diagrams, and lists the responses that the reader can
  open.
- Readers comment on a whole Markdown file or on text they select in it,
  and reply to comments. `flare comments`, `flare comment` and
  `flare reply` do the same from the command line.
- A file with several versions has a version picker, and a Markdown file
  has a word-by-word comparison of any two of its versions.
- `/inbox` lists the files shared with a reader and what is new on each,
  and `/mine` lists the files a person shared.
- The owner shares a file from its reading page with the Share button,
  which suggests people they shared with before.
- With `hosted.no_access` set to `"ask_owner"`, a person who cannot read
  a file can ask its owner for access.
- `hosted.brand` gives a site its own name, logo, links and accent
  colour, and each reader picks a light, dark or system appearance.
- `flare serve` can write metric lines that `flare metrics` totals, and
  `/flare/usage` shows a site's counts without naming anyone. `GET
  /ready` tells a load balancer whether the table and bucket answer.
- `flare people sign-out <person>` ends every session and revokes every
  token of one person on a site.
- Commands print JSON with `--json`, and every failure prints a code and
  the next step. `flare schemas list`, `flare skills install` and
  `flare completion print` serve scripts, coding agents and shells.
- `flare` keeps a local log of how its commands are used, which
  `flare self` reads and `FLARE_USAGE_LOG=off` turns off. Nothing
  uploads it.
- Other programs can use the share API that `flare` uses, which
  `schema/flare-api.schema.json` describes.
- Rust programs can build on flare's crates with their own sign-in,
  stores and teams. The crates are not published on crates.io, where
  `flare-core` and `flare-cli` are other projects' crates.
- flare runs on macOS on Apple silicon and on Linux on arm64 and x86_64
  with glibc 2.34 or later. `brew install crumbkit/tap/flare` installs
  it.
