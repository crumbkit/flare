# Changelog

This file records the notable changes to flare. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and flare follows
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- flare keeps only the image data of each frame of an uploaded animated
  WebP.
- `flare people sign-out` reads which kind of name the table records and
  stops with `flare::config::identity_changed` when the config names the
  other kind. Its result holds `signed_in_during`, and a stop says how
  many sessions it ended and tokens it revoked before it stopped. With
  `--yes` nothing it prints names the person.
- A teams document copy in memory ages by wall-clock time as well as
  running time, so a process frozen for over a minute reads the document
  again on its next call. The stores template lets a sync job replace a
  teams document under `teams/`.
- A flare token can revoke itself with `DELETE /api/tokens/{id}` whether
  or not the admit rule still lists its owner. After an operator takes a
  person off the rule, that person's `flare logout` revokes the token on
  the server and prints `revoked: true`, and the token stays refused if
  the person is listed again. The token gets 401
  `flare::tokens::sign_in_needed` on every other route and on a revoke of
  any other token.
- A teams document gives each team an entry with its directory id and its
  members, `{"teams": {"design": {"id": "03x8tuzt3hqdv5p", "members": [...]}}}`,
  in place of a bare list of members. A grant to a directory team records
  the team's id and opens only while the document lists the team's name
  with that id, so a new group that takes an old group's name opens none
  of the old group's shares. A team that leaves the document and returns
  with the same id opens its grants again. `flare grants`
  shows a grant whose team has another id as `dormant`, and granting the
  team again records the new id. A document in the old form, or with a
  team that lacks `id` or `members`, has another key or repeats another
  team's id, is refused with `flare::teams::document_refused`, naming the
  team. A hosted table stores the id on each team grant item and its
  listing entry, in `team_id`.
- Upgrading a deployment with directory teams: change the sync job to
  write each group's id from the directory, as docs/teams.md says, before
  the upgrade; `flare serve` refuses to start with a document in the old
  form. Every grant to a directory team made before the upgrade records
  no id, shows as `dormant` and opens nothing until the share's owner
  runs `flare grant <id> --with team:<name>` again. Stored teams and
  their grants record no id and need no new grant.
- Granting a team again while its grant is `dormant` because the teams
  document does not list the team answers `flare::teams::not_found`
  (404), or `flare::shares::partly_shared` when the same request named
  people, who are granted first, and the dormant grant is kept. Before,
  such a request skipped the held grant and succeeded.
- A teams document is also refused when one team's entry gives `id` or
  `members` twice. The refusal names the team and holds no other text of
  the document.
- flare-core: `DirectoryTeamId`, `EntryProblem`, `DocumentRefused::Entry`,
  `Teams::directory_id` (default `None`), `Teams::joined` and
  `Teams::listing`, which answer a person's teams with their ids, and one
  team's state with its id, from one read (`DocumentTeams` answers each
  from one copy of the document), `JoinedTeam`, `TeamListing`,
  `EntryProblem::RepeatedKey`, `Grant::team_id`,
  `Grant::with_team_id` and `GrantWrite::team_id` are new, and the grant
  store contract suite gains `a_team_grant_keeps_its_directory_id`.

- One person writes at most 200 comments and replies on one flare, and
  their deleted ones still count. The 201st write fails with the new code
  `flare::comments::too_many_yours`, status 409, and the comment field
  says that the person has written 200 comments and replies on the page.
  The flare's owner has no such limit; the 2,000 of the flare still holds
  for everyone. A hosted table stores one count item for each author on
  each flare, `CMTF#<flare>` / `N#<author>`, kept as long as the flare's
  comments, and counts only comments written after the upgrade.
- One signed-in person makes at most 20 new access requests in one UTC
  day, across every flare. The 21st press of "Ask the owner for access"
  that day writes nothing and answers 429 with a page that says to ask
  again tomorrow and has no button. A press on a flare whose request still
  lives does not count. A hosted table stores one count item for each
  person and day, `ASKBY#<requester>` / `D#<yyyymmdd>`, whose `expires_at`
  lets the time-to-live delete it about two days later.
- The new metric `LimitsReached` counts each refusal at one of these two
  limits, with the `Reason` `comment_limit` or `access_limit`, and names
  no person, flare or title.
- flare-core: `CommentStoreError::TooManyYours`, `FlareError::TooManyYourComments`,
  `Asked::LimitReached`, `NewComment::by_owner`, `MAX_COMMENTS_PER_PERSON`
  and `MAX_NEW_REQUESTS_PER_DAY` are new. `Asked::request` answers an
  `Option`, which is `None` for `LimitReached`. The contract suites gain
  `the_person_limit_holds` and `the_daily_limit_holds`, and
  `a_list_holds_the_newest_hundred` now asks as one person per request.

- A CLI token's item and the label slot that names it carry the token's
  expiry, 90 days after its creation, in `expires_at`, so the table's
  time-to-live deletes both some time after the token ends, usually within
  a few days. A revoke or `flare logout` does not move that time. After the
  deletion the table keeps no record of the token or its owner's address;
  export the table for a longer record. The template is unchanged, because
  its time-to-live already reads `expires_at`. Token items and label slots
  written before the upgrade stay until the operator runs the commands in
  docs/hosting.md under "The table's time-to-live", which add `expires_at`
  only where it is absent and are safe to run twice.
- The released Linux binaries need glibc 2.34 or later, down from 2.39, so
  they start on Amazon Linux 2023. The release fails when a Linux binary
  needs a newer glibc, and it starts each Linux program in Amazon Linux 2023
  before it publishes. docs/hosting.md says that a hosted function sets
  `FLARE_USAGE_LOG=off`.
- A release publishes only when its draft holds exactly the archives and
  SHA256SUMS that its run built, and only one run releases a tag at a time.
- The hosting example now uses a placeholder domain for the content host.
- flare-auth-oidc's `Clock` trait has a second required method,
  `instant`, which returns the monotonic time; `SystemClock` reads it from
  the system and `TestClock` moves it with `advance`. A clock written
  outside flare adds that method. `TestClock::step_back` moves only the
  wall-clock time back, as when the system clock is set back, and
  `TestClock::suspend` moves only the wall-clock time forward, as when the
  host is suspended.
- A proxy site under `hosted.identity`'s `username_claim` lists the people
  its admit rule admits under `proxy.admit.usernames`, each as
  `{"username", "principal"}`, where it used `proxy.admit.emails` with the
  username in an `email` key. Such a site stops `flare serve` after the
  upgrade with `flare::config::invalid`, which names the new list. Its
  operator renames `emails` to `usernames` and each entry's `email` key to
  `username`:

  ```json
  "admit": { "emails": [ { "email": "ana", "principal": "ana" } ] }
  ```

  becomes

  ```json
  "admit": { "usernames": [ { "username": "ana", "principal": "ana" } ] }
  ```

  Every other site keeps its config: a site that names people by address,
  and every `oidc` section, keeps `emails`, and `oidc.admit.usernames` is
  refused because flare's own sign-in admits people by their verified
  address. Who can sign in, and the audience an everyone grant stores, do
  not change.
- A refused admit rule names its key once, such as
  `proxy.admit.anyone must be true`, where a `proxy` section's refusal
  named `proxy.admit` twice. A refused list entry, such as a repeated
  person, now also names its list, such as `oidc.admit.emails`.
- flare refuses a `hosted.origin` or `hosted.content_origin` whose host
  ends with a dot, such as `https://usercontent.example.org.`, and its
  message names the dot. A browser treats that host and the host without
  the dot as one site, so such a content origin shared cookies with the
  site while flare took it for a separate domain. A config that names such
  an origin stops `flare serve` after the upgrade; remove the dot.
- The content host's replies carry `Cross-Origin-Resource-Policy:
  same-origin`, so another site cannot load an uploaded page's address as
  an image, a script, a style or a fetch while its view token lives. The
  reading page's own frame still loads it.
- The content host's `Permissions-Policy` also denies `bluetooth`,
  `serial`, `hid`, `local-fonts`, `window-management` and
  `storage-access`, which makes 26 features.

- `FLARE_USAGE_LOG=off` now turns the flare command's usage log off, with
  the same values as before. `CRUMBKIT_USAGE_LOG` no longer turns it off,
  so a person who set `CRUMBKIT_USAGE_LOG=off` sets `FLARE_USAGE_LOG=off`
  instead.
- The crumbkit crates move to 0.6.18. flare's adoption map and index name
  crumbkit 0.6.18 and adopt its usage-log rules, KIT-8, KIT-USE-1 and
  KIT-USE-2, and the Rust standards map and index name the commit that
  withdrew CLI-7.
- A reader who leaves a flare that reaches them only through a team or an
  everyone grant gets 409 `flare::grants::through_team`, and nothing
  changes. Its recovery is `flare teams remove <team> --with <address>`,
  which also ends the reader's access to everything else shared with that
  team, or asking the flare's owner to revoke an everyone grant. The CLI
  prints that warning before the command and leaves out `--yes`, so
  `flare teams remove` still asks before it removes anyone. Before, the
  answer was 409 `flare::grants::changed` with a retry that failed every
  time, so a script that retried on that code now meets the new code.
- The content host refuses a view token whose sealed address, share id or
  version does not parse, as it refuses one whose person does not parse.
  Before, a malformed address was dropped and the token opened. A token
  sealed by the earlier release still opens.
- A share with images or an HTML file logs the people that the granter's
  list of past recipients could not record, as a share sent as JSON does.
  Every share and version takes one create and one publish step in the
  server.
- `flare teams add` and `flare teams remove` write nothing when one person
  they name is refused, such as `not-an-address`. Before, the people named
  before it were added. A store failure or a limit that stops a change
  part way names the people already changed in the refusal's `changed`
  member.
- Every log line that a request's work writes names the request in a
  `request{request_id=<n>}` span, a store's warning and a usage count
  included. A comment post logs its key in `flare.idempotency.key` when it
  starts and when it ends.
- Each DynamoDB and S3 call takes its time from what remains of its
  request's 30 seconds, and at most 20 seconds.
- The hosted site serves `GET /ready`, which answers 503
  `server::not_ready` while the table or the bucket does not answer, and
  checks them at most once every 5 seconds on each server, including when
  callers hang up part way through a check.

- flare uses crumbkit 0.6.12. Each `flare grant` command that
  `flare requests` prints holds each value as one word in fish, as it does
  in sh, bash and zsh.
- A session or token is refused when the site's domain rule changes. A
  session, login code or token made under a `domain` rule keeps that
  rule's domain, and a `domain` rule refuses one made under another rule.
  After the upgrade to flare 0.1.0, everyone on a site with a `domain`
  rule must sign in again and run `flare login` again.
- `/cli/login` shows the signed-in person a confirmation page before it
  issues a login code. The page names the account, what the `flare`
  command can do, how long its token lasts, and the code that
  `flare login` printed. Allow issues the code; Cancel stops the command at
  once. The page works for 5 minutes and once on each server of the site,
  and the site takes its form only from its own origin. The form's token
  is sealed under the site's sealing keys, so any server of the site can
  answer it, and the site stores nothing new for it. Before, any page on
  another site could send a signed-in browser to `/cli/login` and have a
  login code sent to a loopback port of its choice.
- `flare login` prints three lines on standard error before it opens the
  browser: the server, the code to compare with the confirmation page, and
  that it waits up to 5 minutes. A wait that runs out says "no response
  came back from the browser within 5 minutes".
- A hosted site now starts without a board: `flare serve` with a `hosted`
  section reads no board directory and runs no board program. A `hosted`
  section without `stores` is refused with `flare::config::invalid`. A
  hosted site reads its client secret and reaches its provider or proxy
  before it checks its table and bucket. The hosted site's `/flare/` and
  `/pages/<name>` answer 404, and the brand mark on its pages leads to
  `/`.
- A server address that `flare login` refuses is printed by its scheme and
  host alone, such as `https://flare.example.org`, and text that is no URL
  is printed as "the address". Before, the refusal printed the whole
  address with any user name, password, path or query in it. A refused
  server in `login.json` is not printed at all.
- flare checks the server in `login.json` when it reads the file, as it
  checks a server named on the command line, and refuses a server that is
  not an `https` origin or a loopback `http` origin with
  `flare::state::unusable`, whose recovery is to sign in again. Before, a
  server edited into the file reached the Keychain and every request
  unchecked.
- A `flare login` that replaces a saved login to another server revokes
  that server's token and deletes it from the Keychain once the new login
  is saved. Before, the earlier token stayed active for up to 90 days and
  no flare command could reach it. The login waits up to 5 seconds for the
  earlier server. When that server refuses the revocation or does not
  answer in time, the login still succeeds, the earlier token stays as
  before, and the command prints one line on standard error that names the
  earlier server by its scheme, host and port and says its token could not
  be revoked and stays active until it expires or the next flare login to
  that server revokes it. The line holds no token, code or path.
- `flare logout` revokes the id at the start of the token that the
  Keychain holds, and the id in `login.json` only when the token holds
  none. Before, after a `flare login` that stopped between saving the new
  token and writing `login.json`, logout revoked the earlier token, which
  was revoked already, deleted the new token from the Keychain and left
  it active on the server for up to 90 days.
- flare reads the token id in `login.json` as 32 lower-case hexadecimal
  characters and refuses any other id with `flare::state::unusable`, whose
  recovery is to sign in again. Before, `flare logout` put the id into the
  path of its request as it stood in the file. `flare login` refuses a
  server answer whose token id is not one with
  `flare::network::bad_answer`, and saves nothing.
- `flare login` and `flare activity --since-last` hold a lock file,
  `labels.lock` or `cursors.lock` in `<state home>/flare`, while they read
  and replace `labels.json` or `cursors.json`. Before, two first logins to
  different servers at the same time could drop one server's label, and
  the next login there then did not revoke the earlier token. A command
  waits up to 5 seconds for the lock. When another flare command still
  holds it, the command fails with the new code `flare::state::busy`,
  whose message says another flare command is changing the file and
  whose recovery is to run the command again when that one finishes.
- `flare login` gives each connection to its loopback port 5 seconds to
  send its request. Before, a connection that opened first and sent
  nothing held the browser's callback until the 300 seconds of the login
  had passed, by which time the login code had expired.
- `flare login --label` checks the label before it records the label or
  opens the browser. A label must be 1 to 64 visible ASCII characters and
  spaces, and any other label is refused with
  `flare::login::invalid_label`. Before, the command saved the label, the
  server refused it after the whole browser sign-in, and every later login
  sent it again. A label that an earlier build saved and that breaks the
  rule counts as none, so the next login draws a new label.
- Every flare command that reads the config file, such as `flare serve`,
  `flare login`, the share commands and `flare files sweep`, refuses a file
  that gives one key twice in one object, at any depth, with
  `flare::config::invalid`. The message names the key, such as
  `oidc.admit`, and the line of the second one, and repeats neither value.
  To repair the file, remove one of the two keys. Before this change, flare
  used the last repeated key. A second `admit` rule therefore replaced the
  first without warning.
- Every flare command that reads the config file refuses an `emails` admit
  rule whose list is empty, in the `oidc` and the `proxy` section, with
  `flare::config::invalid`, because no one could sign in. To repair the
  file, list at least one address, or use a `domain` rule.
  flare-auth-oidc's `AllowList::new` refuses an empty list with
  `ConfigError::EmptyAllowList`, and `AllowList` no longer has a default,
  which was an empty list.
- flare-core's `NamedRecipients::new` takes each name as a `RecipientName`,
  which holds 1 or more lower-case ASCII letters, digits, dots, hyphens and
  underscores, in place of any text. The rule for a name in `hosted.names`
  is unchanged.
- docs/environment.md lists every environment variable that flare reads,
  with its purpose, its form, and what happens when it is unset, empty or
  not usable. The environment-variable test fails when flare reads a
  variable that this page does not list.
- When `flare serve` or `flare files sweep` cannot read the table or the
  bucket at start, the `flare::stores::unavailable` message says whether
  "the DynamoDB table" or "the S3 bucket" could not be read. It does not
  print the table's or the bucket's own name. It then gives the AWS error
  code, such as `AccessDeniedException`, or the HTTP status. When the AWS
  SDK reports a dispatch failure that was neither the network nor a
  timeout, it says "no answer came back from the call; the usual cause is
  AWS credentials that flare could not find or that have expired, so check
  the credentials that the host gives flare". When any other call gives no
  error code and no answer, such as for the network or a timeout, it says
  "no answer came; check the network and the region". flare-aws's
  `CheckError::Unavailable` is replaced by `TableUnavailable` and
  `BucketUnavailable`, which each hold a `CallFailure`. A
  `CallFailure::Code` holds an `ErrorCode`, which only flare-aws builds.
- docs/hosting.md says what happens when 64 connections are open, and
  that without a proxy that buffers bodies and replies one client can
  hold all 64.
- The Caddy example in docs/hosting.md buffers request bodies and replies
  up to 5 MiB each.
- Every reply of flare's main host carries `X-DNS-Prefetch-Control: off`,
  as the content host's replies do.
- flare reads at most 8 bodies of routes that need a sign-in at once,
  `Limits::body_reads`, and at most 2 bodies of `/api/tokens/exchange` and
  `/flare/appearance`, which need none, `Limits::open_body_reads`. A
  request with a body that finds its group full answers 503
  `server::busy` before its body is read, and writes nothing.
- A site with a share API refuses a signed-in principal that names no
  person with 403 `auth::not_admitted`, because its `admit` rule names
  people. Every sign-in of flare's hosted site names a person.
- The content host serves an uploaded HTML page with
  `X-DNS-Prefetch-Control: off`. No current browser offers a control that a
  server can send to stop an uploaded page's scripts from opening WebRTC
  peer connections, so that route stays open. Through it the page's
  scripts can send a server of the author's choosing anything the page
  holds, such as what the reader types into it. docs/html.md names the
  routes.
- flare closes a connection when the client has taken nothing more of a
  reply for 30 seconds, `Limits::write_time`, and does not send the rest
  of that reply. A client that goes on reading, however slowly, keeps its
  connection.
- The reading page renders a Markdown share and its diagrams on a blocking
  thread, as the comparison page renders its comparison. The request's
  30-second deadline therefore bounds the render, and a page that takes
  longer answers 503 `server::deadline`.
- A request holds none of the server's 16 in-work slots while its
  body arrives. It takes a slot again once the whole body has arrived, and
  answers 503 `server::busy` when none is free then. The nginx example in
  docs/hosting.md also rate-limits `/api/tokens/exchange`.
- When `hosted.stores` is set, flare checks its `admit` rule on every
  request made for a signed-in person: page requests, `/cli/login`,
  login-code exchange, and every `/api/` route. Under an `emails` rule, a
  person the list does not name gets the responses described in
  docs/hosting.md.
- flare takes the 2026-12-15 cargo group (crumbkit crates, aws-sdk-s3, http,
  hyper and rcgen updates) with every crumbkit crate at 0.6.10, and its
  adoption map and index name crumbkit 0.6.10.
- `login.json`, `labels.json` and `cursors.json` in `<state home>/flare`
  hold `version`, which is 1. `labels.json` keeps its labels under `labels`,
  and `cursors.json` its cursors under `cursors`. flare refuses a file that
  has no version with `flare::state::unusable`, and the recovery names the
  one step that repairs the file. On a computer whose three files an
  earlier build wrote, a person notes the label that `labels.json` gives for
  the server, deletes `labels.json` and `cursors.json`, and then runs `flare
  login <server> --label <label>`, which replaces `login.json`. The label
  makes the server revoke the earlier login's token; without it that token
  stays valid until it expires. A file with a later version is refused with
  the words "<path> has version <n>, which this flare cannot read; upgrade
  flare", and `flare login` refuses a `login.json` of a later version before
  it opens the browser. The recovery of a file whose content flare cannot
  read is the same step in place of the hint to fix or remove the file.
- `flare login` checks that the Keychain program starts before it opens the
  browser. When it does not, as on Linux without `FLARE_KEYCHAIN`, the login
  fails at once with `flare::keychain::unavailable`, the server issues no
  token, and the recovery names `FLARE_KEYCHAIN` and the token command of
  flare's config file in place of a retry. The failure document gives the
  program in `program`.
- Every refusal under `/api/` has a code that `ApiCode` in
  `schema/flare-api.schema.json` lists, with its title, and is a problem
  document with a recovery whatever the request's `Accept` header says. The
  schema also accepts a code that it does not list, because a later release
  may add one. The codes below replace the codes of flare's pages on those
  paths; a page keeps its own.

  | Earlier code under `/api/` | Code |
  | --- | --- |
  | `request::not_found` | `flare::requests::not_found` |
  | `request::method_not_allowed` | `flare::requests::method_not_allowed` |
  | `request::host` | `flare::requests::wrong_host` |
  | `request::peer` | `flare::requests::not_this_machine` |
  | `request::origin`, `request::cross_site`, `request::framed` | `flare::requests::wrong_origin` |
  | `request::headers_too_large` | `flare::requests::headers_too_large` |
  | `request::body_too_large` of a JSON body, over 1 MiB | `flare::requests::body_too_large` |
  | `request::body_too_large` of an upload, over 4 MiB | `flare::requests::upload_too_large` |
  | `request::slow` | `flare::requests::slow_body` |
  | `request::bad_body` | `flare::requests::unreadable_body` |
  | `auth::bad_credential` | `flare::tokens::bad_credential` |
  | `server::busy` | `flare::server::busy` |
  | `server::deadline` | `flare::server::deadline` |
  | `server::fault` | `flare::server::fault` |

- The `flare` command prints those codes too, each with a recovery for the
  command that ran. A file that uploads too slowly fails with
  `flare::requests::slow_body`, which says that the body took longer than
  10 seconds, in place of `flare::network::bad_answer`.
- A 5xx answer that the command cannot read, or whose code it does not know,
  counts as a write that may have happened. After `flare share` the recovery
  checks `flare shares` before the command runs again, and after `flare
  comment` or `flare reply` it repeats the command with the key it sent.
- The server and the `flare` commands that use it are upgraded together,
  because a command of an earlier build does not know the new codes.
- `flare comment-edit` asks before it replaces a comment's text, and
  `--yes` answers in advance, as for `flare comment-delete`. Its help
  declares the command destructive, because flare keeps no earlier text. A
  script that edits a comment adds `--yes`.
- `flare teams show` with several names prints every team that it finds,
  in the order of the names, and names each name that failed, in place of
  stopping at the first failed name. Its JSON holds one entry for each
  team under `data`, as `{"team":"design","members":[{"member":...,
  "role":"owner"}]}`, and each failed name under `failures` with its `key`
  and code. A program that read the flat list of members reads the members
  inside each team's entry.
- `flare logout --json` prints `"label": null` when no login was saved, in
  place of an empty label.
- The API schema gives a listed grant's `role` as `admin` or `reader`, the
  two roles that flare sends. It allowed `owner` too, which no grant has.
- The API schema says that a team that flare keeps always has `owner` and
  `created`, and a team that the deployment's directory keeps has neither.
  It said that any team might lack them. The JSON of a team is unchanged.
- The API schema describes the three audiences of an everyone grant: a
  mail domain, `admitted` and `signed-in`. It still accepts any text for an
  audience and does not check it against the three. The JSON is unchanged,
  and flare-contract still reads an audience as text, so a client reads an
  audience that a later server adds.
- A flare's id has one name in the JSON. An object that describes the flare
  itself gives the id as `id`, and an object that belongs to a flare, such
  as a grant list or an access request, gives the flare's id as `flare`. An
  activity item of a response gives the answered flare as `flare` and the
  answering one as `response`. An answer that holds a whole flare, with its
  title and dates, keeps it under `share`. These fields are renamed:

  | Where | Earlier field | Field |
  | --- | --- | --- |
  | A row of `GET /api/inbox` | `share` | `id` |
  | A row of `GET /api/shares/<id>/responses` | `share` | `id` |
  | A `response` item of `GET /api/activity` | `share` | `response` |
  | A row of `GET /api/access-requests` | `share` | `flare` |
  | `GET /api/grants/<id>` | `share` | `flare` |
  | The answer to `DELETE /api/grants/<id>` | `share` | `flare` |
  | The problem document of `flare::shares::partly_shared` | `share` | `flare` |
  | The failure document of `flare::shares::partly_shared` that the command prints | `share` | `flare` |
  | `flare activity` | the `share` column | the `response` column |
  | `flare requests --long` | the `share` column | the `flare` column |
  | `flare revoke` | the `id` column | the `flare` column |

  Request body fields, query parameters and flags keep their names.
  flare-contract's `ProblemDocument::with_share` is now `with_flare`.
- A flare's owner is `owner` in every answer of the API. A row of
  `GET /api/inbox`, a row of `GET /api/shares/<id>/responses` and a
  `response` item of `GET /api/activity` gave the owner as `by`, and give
  it as `owner` now. The `by` column of `flare activity` keeps its name,
  because it names the person who responded, wrote, edited or deleted.
- The person who wrote a comment or a reply is `by`, as in an activity
  item. A comment and a reply in `GET /api/comments` and in the answers
  of `POST /api/comments`, `PATCH /api/comments/<id>` and
  `DELETE /api/comments/<id>` gave that person as `author`, and give them
  as `by` now. `flare comments`, `flare comment`, `flare reply`, `flare
  comment-edit` and `flare comment-delete` print the `by` column in place
  of the `author` column.
- Every route of the API that lists things gives that list as `items`.
  These lists are renamed:

  | Answer | Earlier field | Field |
  | --- | --- | --- |
  | `GET /api/inbox` | `rows` | `items` |
  | `GET /api/shares/<id>/responses` | `responses` | `items` |
  | `GET /api/search` | `results` | `items` |
  | `GET /api/comments` | `comments` | `items` |
  | `GET /api/search/fields` | `fields` | `items` |

  Every other list keeps its own name: a comment's `replies`, a team's
  `members`, and `revoked`, `granted`, `changed`, `parsed` and `errors` in
  the answers that hold them. The `flare` command's own JSON keeps its
  lists under `data`, as every crumbkit tool does.
- The server, every installed `flare` command and every open reading page
  are upgraded together past these renames. A command of one build and a
  server of the other behave as follows, in both directions:
  - `flare comments`, `flare search`, `flare requests` when the server
    lists at least one request, and `flare activity` on a page that holds
    a response cannot read the answer and fail with
    `flare::network::bad_answer`.
  - `flare comment`, `flare reply`, `flare comment-edit` and `flare
    comment-delete` make their change on the server and then fail with
    `flare::network::bad_answer`, which says that the change may have
    happened. So does a `flare revoke` that the server accepts: it ends
    the grants and then fails. A `flare revoke` of a build before the
    removal of `--everyone` is refused, as that entry says.
  - `flare grants` works, because it reads only the grants.
  - A command that gets `flare::shares::partly_shared` does not name the
    flare that the server created.

  A reading page that was open during the upgrade cannot load its Inbox,
  its responses, its comments or the grant list of its sharing dialog
  again until it is reloaded. It keeps the comments that it had already
  loaded. A comment or reply written on such a page is stored by the new
  server, but the page cannot read the answer and offers Retry. A retry
  sends the same key, so the server stores the comment once, and each
  retry fails the same way until the page is reloaded. Request body
  fields, query parameters and flags keep their names, but `--fields`
  takes column names. A script passes
  `--fields by` to a comment command in place of `--fields author`,
  `--fields response` to `flare activity` and `--fields flare` to `flare
  requests` in place of `--fields share`, and `--fields flare` to `flare
  revoke` in place of `--fields id`.

- A malformed `--key` of `flare comment` or `flare reply`, `--since-last`
  of `flare activity`, comment id of `flare reply`, `flare comment-edit`
  or `flare comment-delete`, or team name of a `flare teams` command is
  refused before flare signs in. The refusal names the argument, such as
  `--key <KEY>`, says what the value must be, and exits with 2. Before,
  `--key` was refused with `flare::comments::invalid` and the comment
  length message, `--since-last` with `flare::requests::bad_query`, and a
  comment id or team name as not found, each exiting with 1. A script that
  matched those codes for a malformed value now gets exit code 2. A
  malformed name in `flare teams show` now refuses the whole command line
  in place of failing that name alone.
- The help of every command that reaches a flare server, a hosted site's
  stores or the browser says `open-world` in its effects line, and
  `flare commands list` reports the same. These are `serve`, `login`,
  `logout`, `share`, `show`, `grant`, `revoke`, `grants`, `requests`,
  `shares`, `activity`, the comment commands, `search`, `teams`,
  `recipients` and `files sweep`.
- The recovery for a login labels file that flare cannot use lists its
  steps in order: write down each server's label, delete the file, then
  run `flare login` with its noted label once for each server, last for the
  server being signed in to.

### Removed

- The crate flare-auth-loopback and the `PagesViewed` metric are gone.
  An admit rule no longer accepts a `reach` key; delete it from every
  config. A config whose admit rule holds it is refused with
  `flare::config::invalid`, which names `reach`.
- flare no longer reads or writes a board. The crate flare-board, `flare
  publish`, `flare bind` and `flare open` are gone, and so are the local
  site, its launch host and its Google sign-in: `flare serve` serves only a
  hosted site and refuses a config without a `hosted` section. `--board`,
  `--board-program`, `--port`, `--idle-exit` and `FLARE_BOARD` are gone,
  and so are the codes `flare::board::*`, `flare::server::not_running`,
  `flare::server::already_running`, `flare::bindings::*`,
  `flare::pages::not_found`, `flare::pages::template_flaws`,
  `flare::pages::unknown_format` and `flare::pages::unreadable`.
  `flare/serve/v1` has only `stopped`.
- `flare grant --everyone` and `flare revoke --everyone`. `--with everyone`
  grants and ends the grant to everyone signed in, as it does for `flare
  share`. `flare shares --everyone` and `flare search --everyone` stay,
  because they filter a list. `POST /api/grants/<id>` and
  `DELETE /api/grants/<id>` refuse a body with an `everyone` field with
  `flare::requests::bad_body` (400) and change nothing; such a body names
  everyone as `"with": ["everyone"]`. A `flare revoke` of an earlier build
  always sends that field, so the server and every `flare` command are
  upgraded together.
- The `available`, `audience` and `refusal` fields of the owner's
  `everyone` choice in `GET /api/grants/<id>`. The choice is an object
  tagged by `kind`: `{"kind":"available","audience":"example.com"}`, or
  `{"kind":"refused","code":"flare::grants::everyone_unbounded"}`.
  `flare grants` no longer reads the choice, which it never printed, so
  it lists a share's grants from a server of any build. A `flare grants`
  of an earlier build, run by the share's owner, cannot read the list from
  the new server.
- The `new_comments` field of an Inbox row in `GET /api/inbox`. A row's
  `new` is an object tagged by `kind`, and the `comments` kind holds the
  count: `{"kind":"comments","count":3}`, or `{"kind":"version"}`.
- The `day` field of `flare requests`. `asked` alone gives the time of a
  request: the text shows how long ago it was, such as `3d`, and the JSON
  holds the time in RFC 3339 UTC with milliseconds. A request whose time
  is not an RFC 3339 time fails with `flare::network::bad_answer`.
- The `deleted` field of a comment and a reply in the JSON API, and the
  `deleted` column of `flare comments`, `flare comment`, `flare reply`,
  `flare comment-edit` and `flare comment-delete`. A deleted comment or
  reply has no `body` in the API, and the command prints `"body": null`
  for it. A `flare` command of an earlier build cannot read comments from
  the new server.
- `flare::network::server_error`. A busy, stopped or failed server gives
  `flare::server::busy`, `flare::server::deadline` or
  `flare::server::fault`, and the failure document has no `answer` field.
- `flare::shares::kind_not_served`, which no server sent.
- flare-server's constants `SERVER_BUSY`, `SERVER_DEADLINE` and
  `SERVER_FAULT`; flare-contract's `ApiCode` holds the codes.

### Fixed

- A hosted site whose table does not yet record its teams scans the table
  for team grants under its own limit of 5 minutes before it writes the
  teams marker. Before, the scan ran inside one store
  call's 20-second deadline, so a table too large to scan in 20 seconds
  stopped every start of `flare serve` as unavailable stores. A scan that
  passes the new limit stops the start with "the scan of the table for
  team grants stopped after its limit of 5 minutes, so nothing was
  written".
- flare-aws reads a session guard's `rev` and a login code's `used_by` as
  the 32 lower-case hexadecimal characters a sign-in and a use write. An
  item that holds another value is malformed, so the store answers
  unavailable for it, as it does for an item with another refused value.
- `flare requests --json` leaves out `total` and sets `"truncated": true`
  when the server says that older live requests exist past the 100 it
  lists. Before, it gave the 100 as the total and `"truncated": false`.
- `flare search` with `--all`, or with a limit of 500, sets
  `"truncated": true` when 500 shares arrive, the most one search answers,
  and its text ends with "Showing 500 shares, and more match." Before, it
  read such an answer as the whole result.
- `flare share --dry-run --out` refuses a path that is the file being shared
  or one of its images with `flare::files::same_file`, so it does not
  overwrite those files. It compares files rather than path strings, so
  links and other spellings that resolve to the same file are refused too.
  Other existing files at the output path are still replaced. A dry run
  that wrote its output no longer says that nothing changed.
- `flare recipients list` leaves out `total` and sets `"truncated": true`
  when the server returns 20 people, the most it returns. Before, the
  command reported the number of displayed rows as the total, even when
  the server might have more.

### Added

- `flare people sign-out <person> --config <path>` ends every browser
  session of one person on a hosted site, deletes every login code they
  hold and revokes every unrevoked CLI token they hold, expired or not.
  It finds the person's sessions by the email or person each session
  names. It ends their sessions, waits 61 seconds, ends any session
  created during the wait, then deletes the codes and revokes the tokens.
  Before it changes anything it asks "End every session and revoke every
  token of `<person>` on `<origin>`?", and `--yes` answers that question
  in a script. It prints how many sessions it ended and how many tokens it
  revoked. The usage log records neither the person nor the question. The
  hosting guide's offboarding steps run it after the account is
  suspended.
- The server issues a login code only while the browser's session exists,
  and the exchange writes a token only while the code still holds the
  mark of that exchange's use. A code that `flare people sign-out`
  deleted buys no token, and the exchange answers 403
  `flare::tokens::code_refused`. The exchange judges a code's expiry at
  the time its request body has arrived.
- flare-core's public store traits change. A store written outside flare
  makes these changes:
  - `TokenStore::issue_code` takes the session that the code must
    outlive, as `Option<Digest>`, and answers the new
    `TokenStoreError::SessionEnded` when that session is gone.
  - `TokenStore::use_code` answers a `SpentCode` beside the `UsedCode`.
    A `SpentCode` holds the code's digest and the `SpendMark` this use
    wrote.
  - `TokenStore::create` takes the `&SpentCode` and writes the token only
    while the code still holds that mark, otherwise `CodeRefused`.
  - `TokenStore::active_of(owner)` is new and answers every unrevoked
    token of the owner, expired or not.
  - `TokenStore::codes_of(owner)` and `TokenStore::remove_code(digest)`
    are new and find and delete the owner's login codes, used or not.
  - `SessionStore::sessions_of(person)` is new and answers the digest of
    every session whose email or person names the person.
  - `MemoryTokenStore::fenced_by(sessions)` is new and builds a memory
    token store that checks a code's session in a `MemorySessionStore`.
    A store from `MemoryTokenStore::new()` checks no session.
- `flare self figures list`, `flare self runs list` and `flare self runs
  export` read the flare command's usage log back, beside `flare self
  usage`. The help of `flare self usage` names the log's file and the
  variable that turns the log off.
- The README says what a line of the flare command's usage log holds,
  where the file is, and how to turn the log off.
- `flare completion print` prints the script that registers flare's
  completion in bash, elvish, fish, PowerShell or zsh: the shell that
  `--shell` names, or the one that `SHELL` names. It writes no file; load
  the script from the shell's startup file, such as
  `source <(flare completion print --shell zsh)` in `~/.zshrc`, or save it
  where the shell loads completions. The script asks flare for the
  candidates at each Tab press, and such a request writes no usage log
  line.
- A flare built with `FLARE_BUILD_DEFAULT_SERVER` set signs in to that server
  when `flare login` is run without a server argument, and shows that server
  in `--version`. A value that does not start with `https://` or
  `http://`, or that holds a user name, a password, a path, a query or a
  fragment, fails the build with a message that names the variable and
  does not print the value.
- A hosted site can turn on `/flare/usage`, a page of counts read from its
  table: documents, versions published, people who have shared, documents
  shared with everyone signed in, comments, responses and active teams,
  with a chart and table of the documents shared and the people who shared
  in each of the last 12 complete weeks, under the hosted site's header
  and its appearance menu. No count names a person or a document. `hosted.usage` opens the page to everyone signed in or only to
  the people `hosted.admins` lists, and a site whose admit rule is
  `anyone` must use the admins; left out, the path answers
  exactly as an unknown path does. The page also answers JSON as a `UsageReport`, which an
  agent reads with its `flare login` token as a bearer token; the token is
  checked and refused as on the `/api/` routes, and a refused token
  counts the metric `TokensRefused` as it does there. A count
  scans the table once, at most 500,000 items within 20 seconds, and each
  process keeps its outcome, counts or a failure, for one hour before it
  counts again. A process runs one count at a time. While a recount runs,
  every view gets the earlier counts at once; only a view with no earlier
  counts waits, and it gives back its request slot while it waits. At most
  16 views wait at once (`Limits::usage_waiters`); the next answers 503
  `server::busy` at once, so waiting views never hold every
  connection. A count finishes and keeps its outcome even when the view
  that started it is closed, and a server that stops ends a running count
  before it exits. A failed count says which limit it hit, on the page, in
  the JSON and in one log line. The new failure codes are `usage::admins_only` and
  `usage::unavailable`. flare-core gains `UsageCounts` with a
  contract suite, and flare-aws gains `DynamoUsageCounts`. docs/usage.md
  describes it.
- A hosted deployment brands its site with an optional `hosted.brand`
  section: a `name` that replaces "flare" in each page's header, band and
  title, a `logo` and an optional `logo_dark` shown 24 px high beside it,
  up to 6 header `links`, which move into a Links menu on a phone, and an
  `accent` colour whose hue and chroma flare keeps at its own tokens'
  lightness, so contrast holds in both themes. A bad value stops
  `flare serve` with `flare::config::invalid` naming the key. An SVG logo
  is served sandboxed. docs/hosting.md describes it.
- A reader picks System, Light or Dark from a menu under their initials in
  the header. `POST /flare/appearance` keeps the choice in the cookie
  `__Host-flare_appearance` for a year, and every page, a board page's frame
  included, marks its root `data-theme` from it. docs/reading.md
  describes it.
- The owner and the admins of a flare share it from the reading page. The
  Share button in the header opens a dialog that adds people, teams the
  caller belongs to and, for the owner, everyone signed in, and lists the
  flare's grants with a Remove that asks in its row. The dialog suggests
  the people the caller shared with before: `flare share`, `flare grant`
  and the dialog record each person granted in the granter's own list of
  at most 200 past recipients. `GET /api/recipients` reads that list and
  `DELETE /api/recipients/<person>` forgets one person without changing a
  grant; `flare recipients list` and `flare recipients forget` do the same.
  `GET /api/grants/<id>` gains `everyone` for the owner, which names the
  audience an everyone grant would record or the refusal it would get. The
  grant routes, `GET /api/teams` and the recipient routes take a same-site
  page's session cookie. flare-core gains `RecipientStore` with a contract
  suite, and flare-aws gains `DynamoRecipientStore`. docs/sharing.md
  describes it.
- A hosted site whose config sets `hosted.no_access` to `"ask_owner"`
  lets a signed-in person who opens a flare they cannot read ask its owner
  for access. The page says a flare is at the link without its title or
  owner, and its button posts a same-origin form to `POST /s/<id>/access`.
  A request lives 30 days, and a second press writes nothing. The owner
  sees who asked on the flare's reading page, and `flare requests` lists
  the live requests on their flares from `GET /api/access-requests` and
  builds the `flare grant` command that answers each, with each value
  quoted for a POSIX shell. Without the setting a
  person without access still gets the not-found page. flare-core gains
  `AccessRequests` with a contract suite, flare-aws gains
  `DynamoAccessRequests`, and the metric `AccessRequests` counts stored
  requests. docs/access-requests.md describes it.
- On a hosted site, the reading page of a share with more than one version
  shows a version picker that lists every version newest first, and an
  older version carries a banner that links to the latest and to a
  comparison with it. `/s/<id>/compare?from=<a>&to=<b>` compares the
  Markdown source of two versions word by word, with removed words struck
  through, added words underlined and both counted. It falls back to whole
  lines after 500 ms or past 5,000 changed runs. None of it needs a
  script. flare-render gains `compare`, which uses the similar crate.
- A signed-in reader opens `/inbox` on a hosted site to see every flare
  granted to them directly or through a team, newest activity first, with
  what is new on each since they last opened it: a new share, a new
  response they can open, new comments by others (counted to 50+) or a new
  version. The filters All, New and Responses to mine filter the rows in
  the page, 50 at a time with Show more, and the header counts the new
  rows. Flares open to everyone signed in are left out. The hosted `/`
  leads to the Inbox, and each reading page's header links to it.
  `GET /api/inbox` answers the rows, and `PUT /api/seen/<id>`, which each
  reading page sends once it loads, stores the reader's seen marker. Both
  take the page's session cookie under the comment routes' headers. The
  new failure codes are `flare::inbox::unavailable` and
  `flare::markers::unavailable`. flare-core gains `SeenStore`,
  `ResponseStore::latest_visible` and `CommentStore::latest`, with
  contract suites, and flare-aws gains `DynamoSeenStore`. docs/inbox.md
  describes it.
- flare's compliance report holds the suite `gates`, whose cases are the CI
  jobs that main requires, `board`, `lane`, `flare`, `reading`, `ui` and
  `hosted`, and names the crumbkit/standards commit that its rules' groups
  come from. Those jobs now all run on the daily schedule.
- flare publishes a compliance report. `standards.toml` adopts the Rust
  standards and, in `crumbkit-standards.toml`, the rules of crumbkit's
  standard for the crumbkit crates flare uses. CI's `lane` job judges
  KIT-2, KIT-4, KIT-5, KIT-6, KIT-7, KIT-DUR-1, KIT-DUR-2 and KIT-PROC-1
  and a new `skill` job, which checks the embedded skill's command lines,
  judges KIT-SKILL-1, through `scripts/compliance-results.sh`, and a review
  in `standards.toml` judges KIT-1 and KIT-3. Both jobs also run on the
  daily schedule.
- A reader of a Markdown flare comments on text they select in its
  article. A card opens with the quote, and once sent the comment shows
  in a margin beside the article, or under the paragraph on a phone,
  with its text marked. On a later version the card says when the text
  has moved, or that it changed and the comment is outdated.
  `POST /api/comments` takes an optional `anchor` with the quote, up to
  64 characters before and after it, and the version, and a comment's
  answer carries it back. A delete erases it. The new failure codes are
  `flare::comments::anchor_on_reply`, `flare::comments::anchor_kind` and
  `flare::comments::anchor_invalid`. `flare comments` prints a `quote`
  column before the body. docs/comments.md describes it.
- A hosted deployment can take its teams from its own directory, read
  only. `hosted.teams` set to `{"file": "<path>"}` or
  `{"object": "teams/<name>"}` makes flare read a teams document that the
  deployment's sync job writes, from that file or from that object in the
  stores bucket, and read it again at most once a minute. `flare teams
  list` and `show` work for its teams, every team change answers
  `flare::teams::managed_elsewhere`, and `flare serve` exits with
  `flare::teams::document_refused` when the document cannot be used at
  start. A read that takes longer than 10 seconds is refused as
  unreadable, and a document that names one team twice is refused. Left
  out, or `"stored"`, flare keeps its own teams as before. The stores
  template lets flare read objects under `teams/`. docs/teams.md
  describes it.
- The share API's table records whether its team grants are made under
  stored or directory teams, and `flare serve` exits with
  `flare::config::teams_changed`, writing nothing, when `hosted.teams`
  names the other ones while a team grant remains. Its recovery is the
  `flare revoke` that ends the grant it names. flare-aws gains
  `Stores::teams_kind`, `TeamsKind` and `TeamsKindError`.
- flare-core gains `DocumentTeams`, `TeamsDocument` and a contract suite
  for `Teams`, and `Teams::list` and `Teams::show` have default bodies
  built from the three reads.

- A hosted deployment can name people by username. `hosted.identity` set
  to `{"username_claim": "<claim>"}` makes grants, teams, creators, names
  and tokens key on the username in that claim of the sign-in's token, and
  keeps the verified email beside it. `--with` then takes usernames and
  refuses an address with `flare::recipients::not_a_username`, and a
  sign-in without a username is refused, or answers
  `flare::shares::no_username` on the share API. The share API's table
  records the kind on first start, and `flare serve` exits with
  `flare::config::identity_changed` when the config names the other kind.
  The default, `"email"`, keeps today's behaviour and writes the same
  items. docs/sign-in.md describes it.
- `hosted.everyone_signed_in`, off by default, lets an everyone grant
  under an `anyone` admit rule open the share to every signed-in person.
  Such a grant stores the audience `signed-in`, and opens to no one while
  the setting is off.

- A hosted site can sign people in through the single sign-on proxy in
  front of it. A `proxy` section in place of the `oidc` section names the
  proxy's issuer, flare's audience, the key set address, the cookie, the
  algorithms (RS256, ES256 or both), the identity claim and the admit rule.
  flare accepts the proxy's signed token as that cookie and as a bearer on
  the share API, and checks its signature, issuer, audience, times, address
  and admit rule. A refused token gets 401 `auth::proxy_refused` with no
  redirect, a person the rule refuses gets 403 `auth::not_admitted` with
  the optional sign-out link, and `flare serve` exits with
  `flare::proxy::keys_unavailable` when it cannot fetch the key set. flare
  reads no unsigned identity header. While the key set address is down,
  the keys flare holds keep verifying tokens for up to 24 hours after the
  last successful fetch. docs/sign-in.md describes it.
- flare-server's `Site::Hosted` holds any `HostedSignIn`, which names the
  credential's cookie, what a request with no credential gets and where
  sign-out goes. `OidcAuthenticator` is the default, and flare-auth-oidc's
  new `ProxyAuthenticator` implements it too.
- A `client` section in flare's config file names a server and a token
  command. The share commands then run the command once, send the first
  line of its output as the bearer and save nothing. Its failures are
  `flare::login::token_command_failed`, `token_command_timeout` and
  `token_command_output`. `flare logout` with a token command and no saved
  login revokes nothing, and its document gains `revoked`, which says
  whether a token was revoked.

- A share or a new version can carry its document's images. The share API
  takes `POST /api/shares` and `POST /api/shares/<id>/versions` as a
  `multipart/form-data` body with one `share` part and one `image` part per
  image, named by its path in the Markdown. The server refuses an upload
  over 4 MiB with a 413 whose title names 4 MiB, an image over 5 MiB, more than 10 images, an unsafe,
  repeated or unused path, and anything whose first bytes are not PNG,
  JPEG, GIF or WebP, SVG included, with the new `flare::images::*` codes.
  It checks the caller's right to create or publish before it reads an
  image. It strips each image of its metadata, keeping only the pixels,
  the ICC profile, animation and the EXIF orientation, decodes it under
  limits of 16,384 pixels a side, 40 million pixels in all and 256 MiB,
  and stores it before it writes the version. Each version keeps a table of its images, and
  `GET /api/shares/<id>/versions/<n>/files/<file>` serves a file only when
  that table lists it, in a sandbox. The reading page shows each listed
  image and shows any other relative image as its alternative text.
- `FileStore` gains `delete`, which succeeds for a missing file, and
  `list`, which pages through every stored file with its store time. The
  S3 store deletes with `DeleteObject`, and the stores template grants
  `s3:DeleteObject` on `files/*`.
- flare-core's `sweep_files` deletes the stored files that no version lists
  and that are at least 30 minutes old, at most 10,000 in one run. A run
  starts at a share the caller names and wraps to the start of the list,
  and `FileStore` gains `cursor_at` for that start.
  `flare files sweep --yes` runs it on the table and the bucket that the
  config's `hosted.stores` names, starting at a random share, and prints
  how many files it examined and deleted. A deployment runs it on a schedule, such as hourly.
- A hosted `flare serve` keeps the images of shares in the bucket that
  `hosted.stores` names.
- `flare share` and `flare share --update` send the images that a
  Markdown file shows by a relative path, and stop before sending with
  `flare::images::missing` for a missing image file,
  `flare::images::outside_folder` for one outside the Markdown file's
  folder, `flare::images::body_too_large`, naming the 4 MiB limit and the
  image, when the document with its images is over 4 MiB, and the server's
  own code for more than 10 images, a path the
  server refuses or one the reading page would not show, an image over
  5 MiB, and first bytes that are not PNG, JPEG, GIF or WebP. They print
  the number of images sent.
- The metric `FilesCleanupFailed` counts each refused upload that could not
  delete a file it had stored.
- flare-server's `Sharing::with_files` sets the store that images are kept
  in. Without it, `Sharing` uses `NoFiles`, which refuses every image.

### Changed

- flare takes crumbkit 0.6.5.
- The sharing failures that asked in prose for a repair and another share
  now give a typed recovery in the failure document. An image or HTML file
  that is too large, an image with too many pixels and an HTML file that is
  not UTF-8 give `after` with the repair and then `retry`, so the same
  command runs again; `flare::images::body_too_large` for one image does the
  same. `flare::versions::too_many`, `flare::versions::kind_changed` and
  `flare::comments::too_many` give `run` with `flare share <FILE>`. A
  `flare::tokens::sign_in_needed` refusal of a token command's token gives
  `after` with signing in the way that command expects and then `retry`.
  The share API's own problem documents keep their hints.
- The reading page's Mermaid diagrams are drawn as SVG by flare-server
  with limu-rs 0.2.1 (MIT), so they show with no script, and Mermaid and
  its elkjs layout, whose licence is EPL-2.0 or GPL-3.0-or-later, leave the
  reading bundle. A page whose only blocks are diagrams no longer loads the
  reading script. Flowcharts, graphs and state diagrams have right-angle
  edges, and one drawing serves light and dark through `--limu-*` CSS
  variables that the stylesheet sets from flare's tokens. A diagram limu
  cannot parse keeps its source with "Flare could not draw this diagram:"
  and limu's message, and a source over 50,000 bytes shows as source with a
  note that it is too long to draw. limu's layout differs from Mermaid's,
  and its edge labels are 12 px. flare-render depends on limu and
  limu-scene, evaluated in /evals/flare-diagram-renderers.
- A team in `GET /api/teams`, `GET /api/teams/<name>` and the team
  replies gains `managed_by`, `flare` or `directory`, and a directory team
  leaves out `owner` and `created`, so a client that reads `owner` must
  handle its absence. `flare teams list --json` and the other team
  documents print `managed_by`, and `owner` and `created` are null for a
  directory team.
- `Teams::list` and `Teams::show` in flare-core return `TeamView`, whose
  `owner` and `created` are `None` for a directory team, in place of
  `Team`.
- flare-server's `Site::Hosted` names its sign-in `sign_in`, which was
  `oidc`, and a hosted site's caller is `Side::Hosted`.
- `flare share` without `--title` titles a new flare with the plain text
  of the Markdown file's first level-one heading, written `# Title` or as a
  Setext heading, and uses the file name only when the file has no
  level-one heading or the first one has no text. A heading over 200 bytes
  is cut at a character boundary within 200 bytes. An HTML file and
  `flare share --update` keep their titles as before.
- Who may share, respond and create a team is now a rule each app that
  adopts flare supplies, through flare-core's new `Creators` trait. Its
  one method, `may_create`, is async and can fail with
  `CreatorsError::Unavailable`. `Flares` and flare-server's `Sharing` take
  the rule as a type parameter that defaults to `AllAdmitted`, and
  `Flares::new` takes the rule where it took the `Creators` enum.
  `AllAdmitted` replaces `Creators::Everyone` and lets every admitted
  person create. `CreatorList::only` and `CreatorList::listed` replace
  `Creators::only` and `Creators::listed` and keep their rule. A rule that
  cannot answer refuses a share with the new problem
  `flare::creators::unavailable` (status 503) and a team with
  `flare::teams::unavailable`, before anything is written. The
  `hosted.creators` key and its values are unchanged, so no config needs
  an edit.
- flare's stylesheet takes the light and dark colours of the signed Flare
  mockup, so pages at `/pages/<name>`, the edit form and the conflict view
  change colour.
- `flare activity` reads a per-reader index that flare writes when a
  response is linked and when a share is granted, so one call reads only
  responses the caller can open. A flare's readers can no longer stall its
  owner's activity by posting thousands of responses the owner cannot open.
  A response granted to you after your cursor now shows as new activity.
  `flare grant` indexes every named person again, so repeating a grant
  repairs entries that a failed write left out. One call examines at most
  1,000 index entries and comment events together. Responses linked before this change are not listed until
  their owner repeats `flare grant <response> --re <flare>`.
  [docs/activity.md](docs/activity.md) describes the index.
- A hosted site whose config has `hosted.stores` keeps browser sessions and
  the sign-in sealing keys in DynamoDB, so several processes share them and
  a deploy signs nobody out. A session now expires 12 hours after its last
  extending request, at most 7 days after sign-in, and a request extends it
  at most every 10 minutes. The sealing key rotates every 30 days, and each
  sealed sign-in uses a random nonce. Without `hosted.stores` the in-memory
  stores stay.
- A comment's author and a named cursor belong to the person's address, so
  one person who signs in to the browser and to the CLI under an `emails`
  admit rule is one author and has one set of cursors.
- The comment and activity routes check a session cookie's person against
  the share API's admit rule, as they do for a token's owner.
- The per-person sign-in guard in DynamoDB expires with the 7-day session
  cap, and ending all of a person's sessions deletes it.
- A request whose session extension loses a race with a removal now
  answers as signed out.
- `OidcAuthenticator::start` and `sign_out` are `async`, and
  `OidcAuthenticator::connect_stored` takes the session and key stores.
- More failures give their values in fields of the JSON failure document.
  `flare::login::needed` gives `server`, the saved login's server, which is
  null when no login is saved, and `flare::login::failed` gives `server`,
  the server the browser sign-in was for. `flare::keychain::unavailable` gives
  `action`, the Keychain command that failed: `save`, `read` or `delete`.
  Every refusal of the share API gives `server`, and
  `flare::shares::partly_shared` also gives `flare`, the id of the flare
  that the server created, when the server names a valid flare id.
- `flare::shares::not_found` now recovers with the hint "check the flare
  id" and lists "ask the flare's owner to share it with you" as an
  alternative, in place of one hint that offered both repairs.
- `flare::state::unusable` for a file or directory that the operating
  system does not let flare read, write or create now recovers with the
  hint "fix the state file or directory that the problem names" and lists
  "remove the state file or directory that the problem names" as an
  alternative, in place of one hint that offered both repairs. A saved
  login, labels or cursors file whose content flare refuses recovers with
  the step for that file.
- flare's convention tests now run each example that needs no board, flare
  server, browser or particular date, including the `flare metrics` and
  `flare share --dry-run` examples on fixture files, and compare its output
  with a golden file. They also check every path through flare's help
  against its byte budget.
- A `flare::state::unusable` failure from the saved login or the login
  labels file now names the file at the start of its message, so the text
  form, which prints no fields, says which file to fix. A login.json that
  flare cannot read or parse reads "the saved login <path> could not be
  used: <reason>", and a labels.json that flare cannot read, parse or
  write, or that would pass 64 KiB, reads "the login labels file <path>
  could not be used: <reason>". A state directory that flare cannot create
  for either file reads "the state directory <path> could not be created:
  <reason>". A file past its size limit gives the reason "it is longer than
  4096 bytes" or "it is longer than 65536 bytes". The `path` field keeps
  its value.
- Three failures give the file they name in a field of the JSON failure
  document, so an agent no longer reads the path out of the message.
  `flare::board::program_unavailable` gives `program`, the board program
  flare could not resolve or that did not answer. `flare::state::unusable`
  gives `path`, the file or directory flare could not use: the saved login
  or label file, the state directory it could not create, or the loopback
  state's directory or server file.
  `flare::opener::failed` gives `program`, the opener that did not start,
  ran past its deadline or exited with an error. Each field is `null` when
  flare does not hold the path apart from the message. The messages read
  as before, except that a board program that does not answer now reads
  "the board program /path: did not answer".
- `flare::metrics::unreadable` gives the hint "pass a readable log file"
  and the alternative "pipe the log to flare metrics on standard input" as
  two recoveries, in place of one hint that joined them with "or". With
  standard input on a terminal, its message ends "standard input is a
  terminal".
- A failure that needs a new sign-in now gives a `terminal` recovery for
  `flare login <server>` with the server filled in, because only a person
  can finish the browser sign-in. This covers `flare::login::needed` with a
  saved login, `flare::login::failed`, and the server's
  `flare::tokens::sign_in_needed`, `flare::tokens::code_refused` and
  `flare::shares::no_email`. With no saved login flare does not know the
  server, so `flare::login::needed` gives a hint that names `flare login`.
  These recoveries were `run` recoveries before.
- `flare::network::bad_answer` recovers with a repair and then a retry:
  check that the server runs flare with the share API, then run the same
  command again. In JSON its recovery is of kind `after`. Once `flare
  login` knows its server, every step that would run the login again is a
  `terminal` recovery for `flare login <server>`, because only a person
  can finish the new sign-in. That covers the step after the check of
  `flare::network::bad_answer`, and `flare::network::unreachable`,
  `flare::tokens::unavailable` and `flare::system::unavailable` from the
  exchange, a browser opener that fails with `flare::opener::failed`, and
  a Keychain that refuses to save the token with
  `flare::keychain::unavailable`, all of which recovered with a retry
  before.
- A `flare::shares::partly_shared` refusal names `flare grant` as a call
  with the share the server named, and a `flare::activity::bad_cursor`
  refusal names `flare activity` with the flare ids the command was given
  and without a cursor, with an alternative that runs it with `--since`
  once the right cursor is found.
- `flare activity` prints its next command as a step: in text, a `Next:`
  sentence on standard error with `flare activity <id>... --since <cursor>`
  under it, and in JSON, the same call under `next`. The summary line
  `Next: --since <cursor>` on standard output is gone, and the JSON
  `summary.cursor` and `summary.more` stay.
- The project is renamed from hangar to flare. The crates are `flare-core`,
  `flare-auth-loopback`, `flare-auth-oidc`, `flare-board`, `flare-render`,
  `flare-server`, `flare-aws` and `flare-cli`, and the command is `flare`.
  Failure codes start with `flare::`. The cookies are `flare_session` and
  `flare_oidc_state`, with the `__Host-` prefix on the hosted site. The
  config file is `flare/config.json` under `$XDG_CONFIG_HOME` or
  `~/.config`, the state directory is `$XDG_STATE_HOME/flare`, the Keychain
  service is `flare-oidc-google`, and the environment variables start with
  `FLARE_`. The record types are `flare/page/v1`, `flare/binding/v1` and
  `flare/edit/v1`, and the home path is `/flare/`. flare reads none of the
  old names: a browser signs in again, a config file moves from
  `~/.config/hangar` to `~/.config/flare`, a running `hangar serve` is
  stopped and `flare serve` started, and each page that hangar published is
  published again with `flare publish`. The entries above and below this
  one use the names of the time they were written.
- `Email` moves from `hangar-auth-oidc` to `hangar-core`, which
  `hangar-auth-oidc` re-exports. Parsing one answers a `ParseError`, and
  `ConfigError::Email` is gone.
- The record suite's concurrent-writes clause races the two fixture bodies
  that differ from the record's current body, so a store may answer a
  write of the current body without writing.

- `OidcConfig::new` in `hangar-auth-oidc` takes an `Admit` rule in place of
  an `AllowList`. Wrap an existing allow-list in `Admit::Emails` to keep its
  behaviour.
- A pending sign-in in `hangar-auth-oidc` is sealed with AES-256-GCM into
  the kept-state cookie, and the server keeps no table of them, so any
  number of sign-ins can be in progress and a restart voids them all. A
  kept value is refused 10 minutes after its start. A replayed callback is
  refused by the provider as `CodeRejected`.
- The local sign-in host reads its kept-state cookie byte by byte, as the
  hosted site does, so a non-ASCII cookie that another app set on
  `localhost` no longer fails a sign-in.
- `OidcAuthenticator::complete` takes the browser's current session
  credential, if any, and ends that session only when the new one is
  created. A principal keeps at most 8 sessions; a ninth sign-in ends its
  session that expires first.
- `App::new` in `hangar-server` takes a `Site` in place of a `Gate` and a
  `StateDir`.

### Added

- A signed-in reader of a shared Markdown page sees its comments and
  replies under the article, writes a comment on the whole page and replies
  to any comment. The line under the title shows the comment count as a
  link to the comments. Every reading page now loads the comments script,
  and its policy allows requests to its own origin.
  [docs/reading.md](docs/reading.md) describes the section.
- The reading page's foot says "Shared with Flare", and shows a Get Flare
  link to a reader who has never shared a flare when the config sets
  `hosted.get_flare`, an https address that the link opens in a new tab.
  A reader who owns a share, and the share's owner, see no link, and a
  site without the setting shows the link to no one.

- A hosted site shows a Markdown share at `/s/<id>` to a signed-in reader
  the share is granted to, in the signed Flare layout: a header with the
  flare name and the reader's initials, a line naming who shared it, with
  whom, the version and the date, then the article. `?version=<n>` shows an
  older version. A refused share and a missing share give the same
  not-found page. Mermaid diagrams are drawn, code is coloured by Shiki
  with a Copy button, tables scroll in their own box on a narrow screen,
  and a "Figure N." paragraph directly after a diagram, table or code block
  becomes its caption. `docs/reading.md` lists the languages and diagram
  types. The page uses IBM Plex Sans and JetBrains Mono, which flare
  serves from its own origin at `/flare/assets/`; they are vendored in
  `crates/flare-server/fonts/` with their SIL Open Font License files, and
  no request goes to a third-party font host.

- `flare teams create`, `add`, `remove`, `list`, `show`, `transfer` and
  `delete` manage named teams of people. `flare share` and `flare grant`
  grant a share to a team with `--with team:<name>`, and the owner grants it
  to everyone signed in with `--with everyone` or `--everyone`.
  `flare revoke` ends grants and `flare grants` lists them. Deleting a team
  removes its grant from every share and then frees its name, and a new
  team of that name gets none of the old team's access; a delete that
  stops midway goes on when the owner runs it again. `flare teams transfer`
  hands a team to one of its members. An everyone grant opens the share
  only to the people the `admit` rule admits, widens with an `emails` list,
  and is refused under an `anyone` rule. A share's Admin sees a grant to a
  team they are not in as `team:*`, in `flare grants` and on the reading page. Team members see the responses and comments on flares
  their team can open in `flare activity`. `docs/teams.md` gives the life
  of teams and group grants.
- `flare search '<query>'` and `GET /api/search?q=<query>` find the shares
  you own and the shares granted to you directly or through a team whose
  titles match a short query. A search leaves out the shares open to
  everyone signed in unless it is given `--everyone`, or `everyone=true`
  in the API, and the API answers 400 `flare::requests::bad_query` for
  any other value of `everyone`. The query takes words, "quoted phrases",
  `type:markdown` or `type:html`, `from:me`, `from:` an address or a name
  the server knows, a comma for any of, and a leading minus to leave a part
  out. A query with an error runs nothing: the API answers 422 with each
  error's code, span and fix, and `flare search` prints a caret line under
  each error and exits with 2. `GET /api/search/fields` lists the filters.
  docs/search.md describes the syntax, and
  `crates/flare-query/cases/search-cases.json` holds the cases every parser
  of it must pass.
- `GET /api/shares` answers `next`, a cursor, when more shares follow the
  page, and takes `cursor=<cursor>` to read the page after it.
  `flare shares --cursor <CURSOR>` resumes a list, a list cut by `--limit`
  names the next call with its cursor, and `flare shares --with-me --all`
  lists every share granted to you, past the 500 that one answer holds.

- `flare skills install` writes flare's agent skill to `flare/SKILL.md` in
  each of `~/.claude/skills`, `~/.agents/skills` and `$CODEX_HOME/skills`
  that exists, or in the directory that `--dir` names. The skill tells an
  agent how to sign in, share, read, grant and follow responses with
  `flare`, and the binary carries it, so the skill matches the installed
  version. Install replaces only a copy that flare wrote, and `--force`
  replaces any other. `flare skills check` lists each copy that is missing
  or differs and exits with 1 when it lists one, and `flare skills print`
  prints the skill.
- `flare schemas list` lists the JSON documents that flare prints, and
  `flare schemas show <id>...` prints the JSON Schema of each of 1 to 100
  ids, so an agent learns the shape of `flare ... --json` from flare
  itself. An id that names no document fails with
  `flare::schemas::not_found`, whose recovery runs `flare schemas list`.
- Each tagged release attaches `flare` for macOS on Apple silicon and for
  Linux on arm64 and x86_64, and `brew install crumbkit/tap/flare` installs
  it. `docs/releasing.md` says how to install flare and how a release is
  cut.
- `flare show <id> [--version n]` prints one version of a share you can
  open, with its title, owner, your role, the latest version and the
  Markdown. `GET /api/shares/<id>` takes `?version=n`, and its answer
  names the version it holds.
- `flare share <file> --dry-run` checks the file with the server's own
  checks and renders it with flare-render, with no login and no request,
  and prints what it checked. `--out <path>` writes the rendered HTML.
  It also works with `--update`.
  flare has had no release, so the `flare/share/v1` document changes in
  place under the pre-release exemption of crumbkit's ADR-0007: `id`,
  `title` and `version` may be null, which a dry run prints, and the
  document gains a `checks` list.
- `flare serve` writes one CloudWatch Embedded Metric Format line on
  standard error for each request, created share, page view, sign-in,
  refused sign-in, token exchange and refused token when its config sets
  `"log": { "metrics": true }`. The setting is off when the config leaves
  it out. The lines hold counts only: a page view is one page response,
  no line names a person, a token, a session or a share, and no route
  serves the counts. `flare metrics [<file>...]` totals the lines of a log
  by day and by metric. `docs/metrics.md` lists every metric.
- `flare share <file> --update <id>` publishes the file as the next version
  of a share you own, through `POST /api/shares/<id>/versions`. Readers
  open the new content at once, and `flare share` and `flare grant` print
  the share's version. The option refuses `--title`, `--with` and `--re`.
- `flare comments`, `flare comment`, `flare reply`, `flare comment-edit` and
  `flare comment-delete` let a person comment on a flare they can open,
  reply to a comment, and change or delete their own. A comment is 1 to
  8,000 characters, a flare holds 2,000, a reply has no replies, and a
  repeated `--key` writes nothing new. When a comment or a reply sent
  without `--key` fails in a way that may have saved it, the recovery
  repeats the command with `--key` and the key flare drew, so running it
  cannot post the comment twice. The hosted page sends the same
  requests with the session cookie when the request is same-origin, and its
  replies carry `connect-src 'self'`. Opening a share returns its
  count of comments.
- `flare activity` lists comment, reply, edit and delete events with
  responses. `--since-last <name>` starts from the larger of this
  computer's saved cursor and the server's, and saves where the run ends in
  `<state home>/flare/cursors.json` and in `PUT /api/cursors/<name>`.
  `docs/comments.md` gives the life of a comment and of a cursor.
- `SessionStore::remove_all_of` deletes every session of one person.
- `flare login <server>` signs in to a hosted flare in the browser and
  keeps a token in the macOS Keychain. The server stores only the token's
  SHA-256 hash, and a token expires 90 days after its creation. A new login
  with the same label revokes the older token, and `flare logout --yes`
  revokes the token and deletes it. A token stops working once the
  server's `emails` admit rule no longer lists its owner.
  `docs/tokens.md` gives the life of login codes and tokens.
- `flare share <file> --with <addresses> --re <flare>` shares a Markdown
  file with named people as a response to flares. `flare grant`, `flare
  shares` and `flare activity` grant a share to more people, list shares
  and list the responses to flares. A flare the caller may not read answers
  exactly as a missing one, and activity gives no count of hidden
  responses.
  A response is also shared with the owner of each flare it responds to,
  as Reader, unless they already hold a role on it.
- `flare serve` serves the share API on a hosted site whose config has
  `hosted.stores`. `hosted.creators` lists who may share, and the admit
  rule `{ "anyone": true }` admits every verified address.
- `flare-contract` holds the share API's request, response and problem
  types and their JSON Schema. Every refusal is an RFC 9457 problem
  document with a `flare::<area>::<kind>` code.
- `flare-aws` keeps login codes, CLI tokens and response links in DynamoDB
  through `DynamoTokenStore` and `DynamoResponseStore`. The table deletes
  expired login codes through its time-to-live on `expires_at`.

- `hangar-aws` keeps shares and grants in one DynamoDB table and files in
  an S3 bucket, through `DynamoShareStore`, `DynamoGrantStore` and
  `S3FileStore`. Each write is one transaction, so a grant or revoke lands
  only while its writer is still an admin and the grant holds the role the
  writer read. A write whose answer is lost is resent with the same token
  and, at the 20-second deadline, settled by a consistent read.
  `HostedConfig` reads the region, table and bucket and refuses any
  credential key; credentials come only from the AWS provider chain.
  `infra/hangar-stores.template.json` defines the table, the private bucket
  and the IAM policy the stores need.
- `hangar-core` defines the validated types of pages, bindings, records,
  provenance and principals, the `Authenticator`, `PageStore` and
  `RecordStore` traits, in-memory stores, and a contract suite for each
  trait that every implementation runs from its own tests.
- `hangar-auth-oidc` signs people in with an OpenID Connect provider such as
  Google. It runs the authorisation code flow with PKCE, verifies the RS256
  ID token, admits only verified emails on its allow-list, keeps sessions in
  memory and reads the client secret from the macOS Keychain.
- `hangar-auth-oidc` can admit every verified account of one Google
  Workspace domain with `Admit::Domain`. The signed `hd` claim of the ID
  token decides membership, and the email's domain does not. A sign-in
  without `hd` is refused as `NoHostedDomain`, and one with another `hd` as
  `OtherHostedDomain`. Each admitted account signs in as its email, and
  `authorize` allows it while one of its sessions is live.
- `hangar-auth-loopback` signs in the person who runs a local hangar server.
  Each server gets a random `h-<32 hex>.localhost` host name and a bearer
  token, which it writes to a private server file. A one-use launch code,
  valid for 60 seconds, sets a host-only session cookie. Every request is
  checked for a loopback peer, the exact Host and, when it changes
  something, the server's own Origin.
- `hangar-board` keeps pages, bindings and record edits in a board. Its
  `BoardStore` runs the board program for every read and write, so each
  publish, save, move and edit is one commit. A page version is the commit
  that made it. Each record edit adds a `hangar/edit/v1` record that names
  who made it and from which version, in the same commit. A typed Markdown
  record, such as a task, reads as one JSON object with its prose under
  `$body`.
- `RecordStore::read_all` reads several records at one state of the store,
  and every page store reads a binding's fills with it, so a fit check
  never mixes two states of the records. Its default body reads the paths
  in turn.
- `RecordFixture::with_bodies` and `PageFixture::with_bodies` run the
  contract suites with bodies in a store's own form.
- `hangar-render` renders a page and the records that fill its slots into a
  whole HTML document, with Markdown pages shown as prose and raw HTML shown
  as text. `check_page` refuses a Mustache template in which a record value
  could choose a URL or a style, add markup or reach a partial. `edit_form`
  draws the form that edits a filled slot's editable fields, `FormPost` and
  `Edit::apply` turn its post into a record write or a conflict, and
  `conflict_view` shows the conflict and saves the edit onto the newer record.
- `hangar-server` serves a board's pages and bindings on loopback
  addresses. Each page renders inside a sandboxed `srcdoc` frame under a
  frame policy. A binding shows one edit form per editable slot, and a
  post writes the record only when its form token matches the session,
  binding, slot and record version it was drawn for; a stale form shows
  the conflict view. The person who runs the server signs in with a
  launch code, and accounts that the config admits sign in with Google
  through `localhost:8740`. Every refusal has a code, as an RFC 9457
  problem document or a small HTML page.
- The `hangar` command: `hangar serve`, `hangar open`, `hangar publish`
  and `hangar bind`, built on crumbkit.
- `BoardStore::check_program` in `hangar-board` checks that the board
  program can read history.
- Dropping the future of a `hangar-board` call before it resolves stops
  the board child's process group and waits until the child has ended. A
  caller that gives up on a write, such as a request past its deadline,
  knows that the write will not commit later.
- `hangar serve` serves a board's pages as a hosted site on a host behind a
  TLS-terminating proxy when its config has a `hosted` section with an
  `origin` and a `listen` address. People sign in with Google through
  `<origin>/auth/oidc/start` and read `/`, `/hangar/` and `/pages/<name>`.
  The hosted site refuses a request with another Host, an Authorization
  header, or a cross-origin or cross-site write; sets only `__Host-`
  cookies; sends HSTS on every reply; writes no server file; and never
  exits by itself. docs/hosting.md says how to run it behind a proxy.
- `FileSecret` in `hangar-auth-oidc` reads the client secret from a file
  that is regular, owned by the running user or root, not group- or
  world-writable, and 1 to 4,096 bytes long. `hangar serve` reads it from
  `oidc.client_secret_file`, which a hosted config requires.
- `hangar-server` takes a `Site`, either `Site::Local` with the gate and the
  state directory or `Site::Hosted` with a `PublicOrigin` and the OpenID
  Connect authenticator. `Limits::token_calls` caps the sign-in callbacks
  that wait on the provider at once. A callback past the cap waits for a
  slot in arrival order for up to `Limits::token_wait`, and at most
  `Limits::token_waiters` wait at once; a callback that finds the queue
  full or whose wait runs out answers 503 `server::busy`.
- `SignedIn::session_secret` in `hangar-auth-oidc` gives the secret of the
  session credential, so a server can set it as a cookie without matching
  on the credential's kind.
- `hangar-core` has shares: a Markdown document that one owner publishes in
  numbered versions and opens to named people with a Reader or Admin grant.
  The `Shares` service decides every request from the caller's verified
  email, the share and its grants. A person with no grant gets the same
  `NotFound` as for a share that does not exist, a revoke takes effect on
  the next request, and an admin manages readers and cannot touch another
  admin or publish. A share holds at most 100 versions and 256 grants, and
  one owner at most 500 shares; a write past a limit is refused and writes
  nothing.
- `ShareStore`, `GrantStore` and `FileStore` in `hangar-core`, each with a
  contract suite and an in-memory store behind the `testing` feature. A
  grant or revoke names the role its writer saw and the admin it acts
  under, and the store refuses it when either changed.
- `Principal` carries the email address that its sign-in verified
  (`Principal::with_email` and `Principal::email`), and `hangar-auth-oidc`
  sets it under both admit rules.

### Fixed

- A comment on text that did not change no longer says on a later version
  that the text has moved. Before this fix, the words of the banner that an
  older version shows above its text counted as part of that version's text.
- An upload to a hosted site keeps the files of a share or a version that
  DynamoDB saved without answering. Before this fix flare could read a
  throttle of the next try as "nothing was written" and delete the files of
  the share it had just saved. flare now sends each DynamoDB write itself,
  without the AWS library's own retries. A write that met a server error or a
  closed connection is sent again within milliseconds, and a write that ran
  into its timeout is sent again after 6 seconds.
- A reader who selects text in a page before its comments have loaded gets
  the comment card once they load. The card did not open, and the selection
  was lost when a comment was already on the same text. An open, empty card
  also stays when another person's comment on the same text arrives.
- The managed policy in `infra/flare-stores.template.json` grants
  `dynamodb:BatchGetItem` and `dynamodb:Scan` on the table. Without them a
  grant to a person who holds responses did not finish its index writes,
  and a new deployment could not record its identity marker on its first
  start. A test now fails when flare-aws calls a DynamoDB operation that
  the template does not grant, or when the template grants an action that
  no code calls. docs/hosting.md says how an existing stack takes the new
  policy.

- The key cache measures each age (the hour before a fetch, the minute
  between fetches and the 24 hours that held keys answer while fetches
  fail) as the larger of the monotonic time and the wall-clock time
  elapsed, where a clock set back counts as no time. A clock set back no
  longer extends or revives a held key, and a host woken from a suspend
  still counts the time it slept. Before this fix, a clock that ran a week
  fast kept a rotated-out key working for that week, and a clock set back
  revived a held key the cache had refused, for up to a day.
- `flare teams create` on a server whose teams come from another directory
  answers `flare::teams::managed_elsewhere` without removing any grant.
  Before this fix it first removed every grant other owners had made to a
  team of that name that the directory no longer listed. On a server that
  manages its own teams, one create removes at most 200 grants left under a
  free name; when more are left it makes no team, answers
  `flare::teams::unavailable`, and a repeat removes the next 200.
- `flare shares --with-me --everyone` no longer skips shares open to
  everyone when an earlier page read everyone grants that the current admit
  rule no longer opens to the caller.
- A release run whose `release` job cannot read whether the tag already has
  a release, because of a token, rate-limit, network or GitHub fault, now
  prints gh's error and `could not read whether <tag> has a release, so the
  job made no release; re-run the failed jobs once GitHub answers`, and
  fails before any write. Before this fix the job treated every failed read
  as "no release" and ran `gh release create`, which hid the cause and could
  give a tag a second release beside a draft that an earlier run left.
- `flare share` and `flare share --update` no longer tell the caller to run
  the same command again after the server answers with success and flare
  cannot read the answer, or does not answer a request it was sent,
  because the server may already have made the share or the version, and
  a second run would make a second one. The failures keep their codes,
  `flare::network::bad_answer` and `flare::network::unreachable`, and
  their recovery says to check that `flare shares` does not already list
  the share or the version before running the command again. A 502, 503
  or 504 answer with no problem document, which a proxy in front of the
  server may send after the server made the share, gets the same check,
  and so does the server's own `flare::shares::unavailable` refusal of a
  share or a version, which it sends when it does not know whether the
  write happened; `flare shares` keeps the retry for that refusal. A
  connection that was refused sends nothing, so it keeps the retry, any
  other answer that is not a success keeps the server check and retry, and
  other commands keep their recoveries.
- The recoveries of `flare::server::not_running` and
  `flare::server::already_running` carry the `--board` that the failed
  command was given, so the next `flare serve` or `flare open` names the
  same board. A `flare::server::port_in_use` for the sign-in port or the
  hosted listen address, which `flare serve` cannot move, asks for the
  program that holds the port to stop before `flare serve` runs again; a
  held `--port` still recovers with `flare serve` without `--port`. The
  `flare serve` call of `port_in_use` keeps the failed command's `--board`,
  `--board-program`, `--config` and `--idle-exit`, so a hosted server is
  not run again as a local one.
- Sign-ins that arrive while another sign-in is fetching the provider's key
  set wait for that fetch and take its outcome. When the fetch fails, each
  of them is refused with the same `ProviderUnavailable` or
  `ProviderMisbehaved`, so ten sign-ins that arrive while the provider is
  down cost one fetch and one request deadline. Before, each waiting
  sign-in fetched again in turn, or was refused as an unknown key. A
  sign-in that is dropped during its fetch no longer stops the next
  sign-in with a new key id from fetching for 60 seconds.
- `BoardStore` publishes a page whose first publish wrote its files and
  made no commit, which a put stopped at its deadline or answered
  `board::put::head_moved` leaves behind. The page's first committed
  version names no previous version. Before, every later publish of that
  page answered `Unavailable` until a person deleted the files.
- `save_binding`, `move_binding`, and a publish or a binding whose origin
  is a page version refuse a version that `HEAD` cannot reach, such as one
  on another branch or one a reset orphaned, so a binding can no longer pin
  a version that `versions` does not list. Reading a version with `at`
  still reads one commit. `docs/board-store.md` holds flare-board's state
  tables, crash points, invariants and accepted gaps.
