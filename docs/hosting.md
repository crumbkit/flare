# Running flare on a host

`flare serve` serves a hosted site when its config has a `hosted` section,
which must name its `stores`. flare serve takes no `--board` or
`--board-program`. People sign in with Google, or through a single sign-on
proxy in front of the site. They can read only the shares that are granted
to them. This page says what the operator sets up around it, and
[sign-in.md](sign-in.md) describes the proxy sign-in.

## The host

The released Linux binaries need glibc 2.34 or later. Amazon Linux 2023 has
glibc 2.34, and so do the Lambda runtimes built on it. A host with an older
glibc cannot start the binary. [releasing.md](releasing.md) says how the
binaries are built and checked.

A hosted function, such as a Lambda function, sets `FLARE_USAGE_LOG=off`.
Each run of `flare`, `flare serve` included, writes a usage log line to the
state directory under `$XDG_STATE_HOME` or `$HOME`, which the README's usage
log section describes. A function's home folder is often unset or read-only,
and its files do not outlive the instance. With `FLARE_USAGE_LOG=off`, flare
writes no line and creates no folder.

## What the hosted site serves

- `/up`, for health checks. It answers 200 with no sign-in.
- `/ready`, which answers 200 when the table and the bucket answer, and
  503 `server::not_ready` when one does not, with no sign-in. Each server
  keeps the outcome of its last check for 5 seconds from the check's
  start, so requests to it cause at most one check of the stores every 5
  seconds, even when callers hang up part way through a check. A check
  that did not finish counts as not ready for those 5 seconds. A deploy step or
  an operator calls it; the proxy's health check calls `/up`, because a
  check that failed on every server at once during a store outage would
  take every server out of service.
- The site serves its stylesheet and `/`, which leads to the Inbox.
- `/s/<id>`, the reading page of a Markdown share, for a signed-in reader
  the share is granted to. `?version=<n>` shows an older version.
  [reading.md](reading.md) describes the page.
- `/s/<id>/compare?from=<a>&to=<b>`, which compares two versions of a
  Markdown share word by word. [reading.md](reading.md#versions)
  describes it.
- `/mine`, the Shared by me page, which lists the flares the signed-in
  person shared, 50 at a time. [shared-by-me.md](shared-by-me.md)
  describes the page.
- `POST /s/<id>/access`, which asks a flare's owner for access, when
  `hosted.no_access` is `"ask_owner"`. It is the one hosted route outside
  `/api/` that writes, and it takes only a same-origin form post with the
  session cookie. [access-requests.md](access-requests.md) describes it.
- `/flare/assets/<file>`, the reading page's script files, with a cache of
  one year.
- `/auth/oidc/start` and `/auth/oidc/callback`, the Google sign-in. A site
  that signs people in through a proxy answers 404 on them.
- The share API, whose routes the share API section below lists.
- The site answers 404 for every other path.

## The config

```json
{
  "hosted": { "origin": "https://flare.example.com", "listen": "127.0.0.1:8080" },
  "log": { "metrics": true },
  "oidc": {
    "issuer": "https://accounts.google.com",
    "client_id": "<from the Google console>",
    "client_secret_file": "/run/secrets/flare-client-secret",
    "admit": { "domain": "example.com" }
  }
}
```

- `hosted.origin` is the public origin people type: `https://<host>` or
  `https://<host>:<port>`, with no path, not even a trailing slash, and a
  host that does not end with a dot.
- `hosted.listen` is the address of the one plain-HTTP listener, such as
  `127.0.0.1:8080`.
- flare refuses a config that gives one key twice in one object, at any
  depth, and names the key and the line of the second one. Remove one of
  the two keys.
- `oidc.client_secret_file` is required with a `hosted` section. It is an
  absolute path.
- `admit` is `{ "emails": [...] }`, `{ "usernames": [...] }`,
  `{ "domain": "example.com" }` or `{ "anyone": true }`. `emails` lists
  addresses, each as `{ "email": "...", "principal": "..." }`, and
  `usernames` lists usernames, each as
  `{ "username": "...", "principal": "..." }`. Which list a site takes
  depends on its sign-in and on `hosted.identity`; the other list is
  refused with `flare::config::invalid`, which names the list to use:

  | Section | `hosted.identity` | `emails` | `usernames` |
  | --- | --- | --- | --- |
  | `oidc` | `"email"` or `username_claim` | accepted: addresses | refused |
  | `proxy` | `"email"`, the default | accepted: addresses | refused |
  | `proxy` | `username_claim` | refused | accepted: usernames |

  The `anyone` rule admits every Google account with
  a verified address and needs `hosted.creators`. A rule that holds any
  other key, such as the `reach` key of older configs, is refused with
  `flare::config::invalid`, which names the key. Delete the key.
- An `emails` or `usernames` admit rule with an empty list is refused,
  because no one could sign in. List at least one person, or use a
  `domain` rule.
- An `emails` admit rule admits any Google account that says a listed
  address is verified, whatever Workspace domain the account belongs to.
  A personal Google account can be created on an address at any domain and
  keeps that address after the mailbox is lost, so a listed address at a
  domain where someone else, such as a former employee, could have created
  one lets that account sign in. A `domain` rule admits only accounts of
  the Workspace domain, so it avoids this.
- Under a `domain` or `anyone` rule, the server checks a CLI token's
  owner address and the domain whose rule admitted them on each request,
  and neither shows that an account was suspended or left the Workspace
  domain. A token lives up to 90 days after it was issued. To end a
  person's sessions and tokens when they leave, follow
  [Offboarding a person](#offboarding-a-person).
- Register `<origin>/auth/oidc/callback` as the redirect URI of the Google
  client, such as `https://flare.example.com/auth/oidc/callback`.
- `flare serve` logs to standard error. Each line that a request's work
  writes, such as a store's warning, starts with
  `request{request_id=<n>}:`, and the request's `served` line names the
  same number as `request=<n>`, so an operator can find every line of one
  request. A usage count names the request that started it.
- Each store call takes its time from what remains of its request's 30
  seconds, and at most 20 seconds, so no store call runs past the request
  that made it.
- `log.metrics` set to `true` writes a CloudWatch metric line on standard
  error for each request, share, sign-in and refusal. A hosted
  site sets it, so its operator can count use in CloudWatch; it is off
  when the config leaves it out. The counts hold no person, token or
  share, and no route of the site serves them.
  [metrics.md](metrics.md) lists the metrics.
- A hosted config takes exactly one of the `oidc` section and a `proxy`
  section. [sign-in.md](sign-in.md) describes the `proxy` section.
- `hosted.usage` turns on the usage page at `/flare/usage`, for everyone
  signed in or only for the people `hosted.admins` lists. Under an admit
  rule of `anyone` it must be the admins. [usage.md](usage.md) describes
  both keys.
- A config error exits with `flare::config::invalid` and names the key.

## The share API

The share API lets people share Markdown files with named people from the
`flare` command. Every hosted site serves it, so the config's `hosted`
section must have `stores`.

```json
"hosted": {
  "origin": "https://flare.example.com",
  "listen": "127.0.0.1:8080",
  "stores": { "region": "eu-west-1", "table": "flare-shares", "bucket": "flare-files" },
  "creators": ["ana@example.com", "@example.com"],
  "names": { "ana": "ana@example.com" },
  "get_flare": "https://example.com/flare",
  "identity": "email",
  "everyone_signed_in": false,
  "teams": "stored",
  "no_access": "not_found"
}
```

- `stores` names the DynamoDB table and the S3 bucket. The template
  `infra/flare-stores.template.json` creates both, with the table's
  time-to-live on `expires_at` and a managed policy that grants what flare
  needs.
- A stack created from an earlier template picks up a changed policy when
  it is updated with the current template:

  ```sh
  aws cloudformation deploy --template-file infra/flare-stores.template.json \
    --stack-name <stack> --capabilities CAPABILITY_IAM \
    --parameter-overrides TableName=<table> BucketName=<bucket>
  ```

  The stack creates an IAM managed policy without a name, so the deploy
  needs `--capabilities CAPABILITY_IAM`. Without it CloudFormation refuses
  the update with `InsufficientCapabilities`.

  The update changes the managed policy in place and leaves the table and
  the bucket as they are. `flare serve` needs no restart. A stack whose
  policy lacks `dynamodb:BatchGetItem` cannot finish a grant to a person
  who holds responses. A stack whose policy lacks `dynamodb:Scan` makes
  `flare serve` exit with `flare::stores::unavailable` when it first starts
  on a new table.
- flare reads AWS credentials from the AWS SDK's default chain, such as
  the environment, a profile or an instance role. They are never in the
  config.
- `flare serve` reads its client secret and reaches its provider or proxy
  at start, then checks the table and the bucket, and exits with
  `flare::stores::unavailable` when it cannot read them. The message says
  whether the DynamoDB table or the S3 bucket could not be read, and does
  not print its name. It then gives the AWS error code, the HTTP status,
  or says that no answer came back. When the AWS SDK reports a dispatch
  failure that was neither the network nor a timeout, it adds that the
  usual cause is AWS credentials that flare could not find or that have
  expired.
- `creators` says who may share, respond and create a team. Who may
  create is a rule that each app adopting flare supplies: flare-core's
  `Creators` trait, which `Flares::new` takes. The default rule,
  `AllAdmitted`, lets every person the `admit` rule admits create. The
  optional rule, `CreatorList`, allows only listed addresses and domains.
  The `flare` command picks one of these two from `creators` when it
  starts. An app that embeds flare-server passes its own rule, such as one
  that asks its directory for a group, and a rule whose directory does not
  answer refuses the request with `flare::creators::unavailable` (status
  503) before anything is written. In config, `creators` is a list of
  addresses and `@domain` entries, such as `"ana@example.com"` and
  `"@example.com"`,
  where a domain entry admits every verified address at exactly that
  domain and not its subdomains. It can instead be the value
  `"anyone admitted"`, which lets everyone the `admit` rule admits share.
  Under an `anyone` admit rule, `"anyone admitted"` means open sharing:
  any account the issuer verifies, which with Google is any Google
  account, can sign in and create shares. `flare serve` logs a warning at
  start when the config has this combination. A domain entry such as
  `@gmail.com` likewise admits every address at that public domain.
  Without `creators`, everyone a `domain` or `emails` rule admits may.
  An `anyone` admit rule needs `creators` written out, so that letting
  every signed-in person share is a choice. Anything else in `creators` is
  refused naming `hosted.creators`.
- `names` maps usernames, written in lower-case letters, digits, dots,
  hyphens and underscores, to addresses, such as
  `{ "ana": "ana@example.com" }`, so that `flare share --with ana` resolves
  to `ana@example.com`. A full address still resolves as itself, and a name
  that is not listed is refused as not an email address. A bad entry is
  refused naming `hosted.names`.
- `identity` says how people are named: `"email"`, the default, or
  `{"username_claim": "<claim>"}`, which names them by the username in
  that claim of the sign-in's token. Under a username claim, `creators`
  and `names` hold usernames where this page shows addresses, `--with`
  takes a username and refuses an address with 400
  `flare::recipients::not_a_username`, and a caller whose sign-in carries
  no username gets 403 `flare::shares::no_username`. A malformed value
  stops `flare serve` with `flare::config::invalid` naming
  `hosted.identity`. [sign-in.md](sign-in.md) says how each sign-in reads
  the claim.
- `everyone_signed_in`, `false` by default, lets an everyone grant under an
  `anyone` admit rule open the share to every signed-in person. Such a
  grant stores the audience `signed-in` and opens to no one while the
  setting is off; the grant stays until its owner revokes it.
- `no_access` says what a signed-in person sees at a flare they cannot
  open. `"not_found"`, the default, gives the same not-found page as a
  missing flare. `"ask_owner"` gives a page that says a flare is at the
  link and lets the person ask its owner for access, which keeps each
  request in the table for 30 days. That page tells anyone signed in that
  a flare exists at an id they hold, so a deployment turns it on by
  choice. [access-requests.md](access-requests.md) describes it. Any
  other value stops `flare serve` with `flare::config::invalid` naming
  `hosted.no_access`.
- `teams` says where the share API's teams come from. Left out, or
  `"stored"`, flare keeps them in the table and people manage them with
  `flare teams`. `{"file": "<absolute path>"}` reads a teams document from
  that file, and `{"object": "teams/<name>"}` reads it from that object in
  the stores bucket, which the template's managed policy lets flare read
  and nothing else under `teams/`. The deployment's own sync job writes the
  document, such as an export of its directory, giving each team its
  directory id and members as [teams.md](teams.md) shows. The sync job
  replaces the object with a plain put, which the template's bucket policy
  allows under `teams/`. flare only reads the document:
  every team change then answers 403 `flare::teams::managed_elsewhere`.
  `flare serve` reads the document before it listens and exits with
  `flare::teams::document_refused` when it cannot read or use it. A bad
  value stops `flare serve` with `flare::config::invalid` naming
  `hosted.teams`. The table
  records whether its team grants are made under stored or directory
  teams, and `flare serve` exits with `flare::config::teams_changed`,
  writing nothing, when `teams` names the other ones while a team grant
  remains, because that grant would open to another group of people.
  When the table does not yet record the configured teams, the start scans
  the whole table for team grants, for up to 5 minutes. A scan that takes
  longer stops `flare serve` with a message that names the scan and its
  limit, and writes nothing.
  [teams.md](teams.md#switching-between-stored-and-directory-teams) says
  how to switch.
  [teams.md](teams.md#teams-from-the-deployments-directory) gives the
  document's shape and limits.
- `get_flare` is the address that the reading page's Get Flare link opens,
  in a new tab, for a reader who has never shared a flare
  (`docs/reading.md`). It must be an `https` URL with a host and no user
  name or password; anything else stops `flare serve` with
  `flare::config::invalid` naming `hosted.get_flare` before it listens.
  Without `get_flare`, the reading page shows no link to anyone. flare
  sends nothing to the address and counts no clicks.
- `content_origin` is the https origin of the content host, which serves the
  HTML file of an uploaded HTML share to a frame of the reading page
  ([html.md](html.md)). Its host may not end with a dot, because a
  browser treats `flare.example.com.` and `flare.example.com` as one site.
  It must be on a separate domain from `origin`:
  flare refuses a `content_origin` whose host is `origin`'s host on any
  port, a name under that host (`content.flare.example.com` beside
  `flare.example.com`) or a name that host is under (`example.com`). The
  deployment should give it a registrable domain other than the site's,
  such as `content.example`, because the browser then keeps the
  uploaded page's storage and cookies apart from the site's even if a
  sandbox is ever misapplied. flare cannot refuse two sibling names under
  one registrable domain, such as `content.example.com` beside
  `flare.example.com`, because that needs the Public Suffix List, so the
  operator must avoid that shape. The deployment supplies a hostname, a TLS
  certificate and a route that sends both hostnames to the same listener.
  Without `content_origin`, an HTML upload is refused with 422
  `flare::html::no_content_host`.
- A person who is not a creator gets 403 `flare::shares::not_a_creator`.
- A share granted to everyone signed in opens to the people the `admit`
  rule admitted when the grant was made. Under a `domain` rule the grant
  opens to signed-in addresses at that domain. Under an `emails` rule it
  opens to every signed-in person while the rule stays `emails`, so an
  address added to the list later can open every share granted to everyone
  under that rule. Under an
  `anyone` rule the grant is refused with 409
  `flare::grants::everyone_unbounded`, because it would open the share to
  any Google account, unless `everyone_signed_in` is on. [teams.md](teams.md) gives the life of teams and
  group grants.

Routes:

- `GET /cli/login` shows a signed-in person a confirmation page with the
  code that `flare login` printed, and issues no login code.
- `POST /cli/login` is that page's form. The site takes it only from its
  own origin and within 5 minutes of the page being drawn. The form's
  token is sealed under the site's sealing keys, so any server of the site
  can answer it, and each server takes a page once. [tokens.md](tokens.md)
  lists the answer to each refused post. Allow
  sends the browser back to `flare login` with a login code, and Cancel
  sends it back with a cancel mark and no code.
- `POST /api/tokens/exchange` trades a login code for a token.
  [tokens.md](tokens.md) gives the life of codes and tokens.
- `DELETE /api/tokens/<id>` revokes the caller's token.
- `POST /api/shares` creates a share, with its grants and the flares it
  responds to.
- `GET /api/shares?scope=mine|with-me&limit=<n>&cursor=<cursor>` lists
  shares, at most 500 in one answer, newest first. When more follow, the
  answer's `next` holds the cursor to pass as `cursor` for the next page.
  With `scope=with-me`, `everyone=true` adds the shares granted to everyone.
- `GET /api/shares/<id>` reads a share. The owner of a share whose delete
  stopped part way gets 410 `flare::shares::deleting`, and everyone else
  404 `flare::shares::not_found`.
- `GET /api/shares/<id>/document?version=<n>` answers one version as the
  reading page shows it. [documents.md](documents.md) describes it.
- `DELETE /api/shares/<id>` deletes a share and everything stored under
  it. Only the owner may; an admin, a reader and a stranger get 404
  `flare::shares::not_found`. [Deleting a share](#deleting-a-share) says
  what it answers.
- `POST /api/shares/<id>/versions` publishes the next version of a share,
  from a `format` and `content`. Only the owner may, and the answer is the
  share summary with the new `version`.
- `POST /api/shares` and `POST /api/shares/<id>/versions` also take a
  `multipart/form-data` body that carries the document's images, as
  [Images](#images) says.
- `GET /api/shares/<id>/versions/<n>/files/<file>` serves one image of
  version `n`.
- `POST /api/grants/<id>` grants a share to more addresses, to teams as
  `team:<name>`, or to everyone signed in as `everyone`, each in `with`.
- `DELETE /api/grants/<id>` ends the grants that its `with` names, in the
  same three forms.
- `GET /api/grants/<id>` lists a share's grants, with the dormant grants
  of teams being deleted first.
- `POST /api/teams`, `GET /api/teams`, `GET /api/teams/<name>`,
  `PUT /api/teams/<name>/owner`, `DELETE /api/teams/<name>` and `POST` or
  `DELETE` `/api/teams/<name>/members` create, list, show, transfer and
  delete teams and change their members. One `DELETE /api/teams/<name>`
  removes at most 200 of the team's grants and answers `finished: false`
  when more remain; the owner repeats it.
- `GET /api/activity?flare=<id>&since=<cursor>&since_last=<name>&limit=<n>`
  lists the responses and comment events on flares that the caller may
  read, oldest first, at most 100 a page.
- `GET /api/access-requests` lists the live access requests on the
  caller's flares, newest first, at most 100, with `more` set when older
  ones exist. On a site without `"ask_owner"` the list is empty.
- `GET` and `POST /api/comments`, `PATCH` and `DELETE /api/comments/<id>`
  and `GET` and `PUT /api/cursors/<name>` read and write comments and named
  cursors. `docs/comments.md` gives their life.

- Every `/api/` route except the exchange accepts a bearer token. These
  routes also accept a session cookie from a same-origin browser request: a
  share's file, responses, rendered document, and grants (`GET`, `POST`,
  and `DELETE`),
  recipients (`GET` and `DELETE`), the teams list, activity, comment
  routes, the Inbox, and the seen marker. A missing,
  expired or revoked token answers 401 `flare::tokens::sign_in_needed`.
  Under an `emails` admit rule, so does the token of an owner whom the
  list no longer names. Under a `domain` rule, so does a token made under
  another rule. Under an `anyone` rule a token works until it expires or
  is revoked.
- Every refusal under `/api/` is an RFC 9457 problem document with a
  `code` such as `flare::shares::not_found`, whatever the request's
  `Accept` header says. `ApiCode` in `schema/flare-api.schema.json` lists
  every code with its title, and the next section says when the server
  answers those that belong to no one route.
- A flare the caller may not read answers exactly as a missing one, 404
  `flare::shares::not_found`.
- Activity shows only responses the caller may read. It gives no count of
  the others. It reads a per-reader index that
  [activity.md](activity.md) describes.
- The activity cursor is `fc1.` and a base64url position. A cursor flare did
  not write answers 400 `flare::activity::bad_cursor`.
- The share list cursor is `fs1.` and base64url of the list's scope, the
  last entry's time and its share id. A cursor flare did not write, or one
  of the other scope, answers 400 `flare::shares::bad_cursor`, and two
  `cursor` values answer 400 `flare::requests::bad_query`.

### Names in the JSON

The answers of the share API give each of these things the same name in
every route:

- An object that describes a flare itself gives the flare's id as `id`. An
  object that belongs to a flare, such as a comment, a grant list or an
  access request, gives that flare's id as `flare`. An answer that holds a
  whole flare, with its title and dates, holds it under `share`, so a field
  named `flare` always holds an id.
- A response is a flare that answers another flare. An object that names
  both gives the answered flare as `flare` and the answering one as
  `response`.
- A flare's owner is `owner`. The person who wrote or did something, such
  as the writer of a comment, is `by`, beside the time `at`.
- A route that lists things, such as the Inbox, a search, a flare's
  responses or its comments, gives that list as `items`. Every other list
  keeps its own name: a comment's `replies`, a team's `members`, and
  `revoked`, `granted`, `changed`, `parsed` and `errors` in the answers
  that hold them.

The API path `/api/shares`, the `flare shares` command and codes such as
`flare::shares::not_found` keep `share` in their names.

### Refusals of any route

| The request or the server | Refusal |
| --- | --- |
| No route has the path, or the site has no share API | 404 `flare::requests::not_found` |
| The path does not take the method | 405 `flare::requests::method_not_allowed` |
| The Host header is not the origin's host | 403 `flare::requests::wrong_host` |
| The request carries the session cookie without the headers that a page of this site sends, or the browser marks a request with a credential as cross-site or as a frame's | 403 `flare::requests::wrong_origin` |
| The Authorization header is no single `Bearer <token>`, or the session cookie is malformed or sent twice | 401 `flare::tokens::bad_credential` |
| The headers are larger than 32 KiB | 431 `flare::requests::headers_too_large` |
| The body of a route that takes JSON is larger than 1 MiB | 413 `flare::requests::body_too_large` |
| An upload is larger than its limit, which the next section gives | 413 `flare::requests::upload_too_large` |
| The body takes longer than 10 seconds to arrive | 408 `flare::requests::slow_body` |
| The body breaks off | 400 `flare::requests::unreadable_body` |
| 16 requests are in work | 503 `flare::server::busy`, and the request did not start |
| A request's body has finished arriving while all 16 in-work slots are taken | 503 `flare::server::busy`. flare has read the body and has written nothing |
| A request to a route that needs a sign-in has a body while 8 other such bodies are being read | 503 `flare::server::busy`. flare has not read the body and has written nothing |
| A request to `/api/tokens/exchange` or `/flare/appearance` has a body while 2 other such bodies are being read | 503 `flare::server::busy`. flare has not read the body and has written nothing |
| The request takes longer than 30 seconds | 503 `flare::server::deadline`; a write may have happened |
| The server fails while it answers | 500 `flare::server::fault`; a write may have happened |

The content host serves no API, so a request with its name for a path under
`/api/` gets a plain 404 without a code.

### Images

A share or a version sent with images is a `multipart/form-data` body:

- One part named `share` holds the JSON body that `application/json`
  would carry.
- One part named `image` per image has a `filename` that is the path as
  the Markdown wrote it, such as `img/chart.png`.
- Any other part, a second `share` part or an `image` part with no
  filename answers 400 `flare::requests::bad_body`.

The server first checks that the caller may create or publish and that
the recipients resolve, and answers the share API's own refusals. It then
checks the upload in this order, and writes nothing when a check refuses
it:

| Check | Refusal |
| --- | --- |
| The body is at most 4 MiB (`Limits::upload_bytes`), or 4 MiB and 64 KiB when it holds an `html` part | 413 `flare::requests::upload_too_large` |
| Each image is at most 5 MiB | 413 `flare::images::too_large` |
| There are at most 10 images | 422 `flare::images::too_many` |
| Each path is relative, with no empty, `.` or `..` segment, no backslash, colon or control character, and at most 255 bytes | 422 `flare::images::bad_path` |
| No path is sent twice | 422 `flare::images::duplicate` |
| The Markdown shows each path | 422 `flare::images::unused` |
| The first bytes name PNG, JPEG, GIF or WebP, whatever the filename says; SVG is refused | 422 `flare::images::format_refused` |
| The container parses | 422 `flare::images::unreadable` |
| The image decodes as its format | 422 `flare::images::not_an_image` |
| The image is at most 16,384 pixels a side and 40 million pixels in all, and decodes within 256 MiB | 422 `flare::images::too_many_pixels` |

- The server strips each image before it stores it. It keeps the
  compressed pixels byte for byte, the ICC profile, animation, and a new
  EXIF block that holds only the orientation. It drops every other EXIF
  field, GPS included, XMP, IPTC, comments, text chunks and any bytes after
  the image's end.
- The server decodes one image at a time. One decode of an image at the
  pixel limit takes up to about 400 MiB, so give `flare serve` at least
  1 GiB of memory, for example a Lambda function's memory size of 1024 MB.
  Request bodies take at most about 135 MiB more. The server reads at most
  8 bodies of routes that need a sign-in at once, each at most 4 MiB and
  64 KiB, and at most 2 bodies of routes that need none, each at most
  1 MiB. It holds at most 16 more in requests in work. A body being read
  can need a second copy while its parts are joined.
- Each version keeps a table of its images: the path, a random file id,
  the media type and the size. The reading page shows a path the table
  lists from the file route, and shows any other relative image as its
  alternative text.
- `GET /api/shares/<id>/versions/<n>/files/<file>` serves a file only to a
  caller who may open the share, and only when version `n`'s table lists
  the file. A share the caller cannot open, a missing version, an unlisted
  file and a missing file all answer the same 404
  `flare::shares::not_found`.
- The file route's answer has `X-Content-Type-Options: nosniff`,
  `Content-Security-Policy: default-src 'none'; sandbox`,
  `Cache-Control: private, no-store` and `Content-Disposition: inline`.
- The server stores each file before it writes the share or the version.
  When the write is refused, or 5 minutes pass before it starts, the
  server deletes the files it stored before it answers. When the write's
  outcome is unknown, it deletes nothing.
- A delete that fails logs one warning with the share id and the file ids,
  and counts the metric `FilesCleanupFailed`. The answer is the upload's
  own refusal.
- A site whose `Sharing` has no file store answers an upload with an
  image with 503 `flare::shares::unavailable`, and writes nothing.
- A hosted `flare serve` keeps images in the bucket that `hosted.stores`
  names, under `files/<share id>/<file id>`.
- `flare files sweep --yes` deletes the files in that bucket that no
  version lists and that were stored at least 30 minutes ago. It reads the
  same config file as `flare serve`, takes `--config` as `flare serve`
  does, and needs credentials that may read the table and list, read and
  delete in the bucket. It examines at most 10,000 files in one run,
  starting at a random share and wrapping to the start of the list, so
  hourly runs reach every file of a larger bucket over time. It prints how
  many it examined, deleted and left undecided, and whether it stopped
  before it examined every file. Before the files, each run finishes the
  deletes of shares that stopped part way at least 30 minutes ago, as
  [A delete that stops](#a-delete-that-stops) says, and prints how many it
  finished, how many it could not finish and how many marks it could not
  read. `flare serve` runs no sweep, so the deployment schedules
  this command, for example hourly with a cron job, a systemd timer or a
  scheduled task: `flare files sweep --config /etc/flare/config.json --yes`.

## The brand

A deployment gives its site a name, a logo, header links and an accent
colour with an optional `brand` key in the `hosted` section. It needs no
`stores`. Without it, every page looks as it always has: "flare" in the
header, the band and every title, and flare's blue.

```json
"hosted": {
  "origin": "https://flare.example.com",
  "listen": "127.0.0.1:8080",
  "brand": {
    "name": "Acme Research",
    "logo": "/etc/flare/acme.svg",
    "logo_dark": "/etc/flare/acme-dark.svg",
    "accent": "#2b7a63",
    "links": [
      { "label": "Handbook", "href": "https://handbook.example.com/" },
      { "label": "Status", "href": "https://status.example.com/", "new_tab": true }
    ]
  }
}
```

- `name` replaces "flare" in the header of the hosted pages, in the band
  of flare's other pages and in every `<title>`. It is 1 to 40 characters
  with no control character. The foot still says "Shared with Flare", and
  the Get Flare link is unchanged.
- `logo` is the absolute path of a PNG, WebP or SVG file of at most
  64 KiB, typed from its first bytes. `flare serve` reads it once when it
  starts and holds it in memory; flare copies it nowhere. The header shows
  it 24 px high beside the name. `logo_dark`, which needs `logo`, is the
  logo the dark theme shows; without it the dark theme shows `logo`. Each
  file is served at `/flare/assets/brand-logo-<hash>.<type>`, where the
  hash is of its bytes, and is cached for a year, so a changed file
  reaches readers when `flare serve` restarts. An SVG logo is served with
  `Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline';
  sandbox`, so a script in it never runs, and every logo carries
  `X-Content-Type-Options: nosniff`. A hosted image must ship the logo
  files beside the config.
- `accent` is `#` and six hex digits. flare keeps the colour's hue and,
  up to the chroma of its own blue, its chroma, and sets the lightness of
  `--accent`, `--accent-tint` and `--accent-ink` to the levels of flare's
  own tokens in each theme, so links, buttons and focus rings keep at least
  4.5:1 contrast in light and dark. A colour that falls outside sRGB at a
  token's lightness has its chroma lowered until it fits.
- `links` holds up to 6 links, each a `label` of 1 to 24 characters and an
  `href` that is an `https` URL with a host and no user name or password.
  `new_tab: true` opens the link in a new tab with
  `rel="noopener noreferrer"`, and marks it with an arrow and the words
  "opens in a new tab" for screen readers. The links sit in the header
  after the name, before Inbox and Shared by me. On a screen 640 px wide or
  narrower they move into a Links menu, which opens without a script.
- The brand's rules are appended to `/flare/style.css` when `flare serve`
  starts, and the pages link the stylesheet as
  `/flare/style.css?brand=<hash>`, where the hash is of those rules, so a
  changed brand reaches a browser that cached the old stylesheet. A brand
  with only a name, links or one logo adds no rule, and the address stays
  `/flare/style.css`.
- A missing, unreadable, oversized or wrongly typed logo, a bad name,
  accent or link, more than 6 links, `logo_dark` without `logo`, or an
  unknown key in `brand` or in a link stops `flare serve` with
  `flare::config::invalid` naming the key, such as
  `hosted.brand.links[2].href`, before it listens. The message never
  repeats the refused value.
- The reader chooses light, dark or system appearance from the menu under
  their initials ([reading.md](reading.md#appearance)), on a branded site
  and on an unbranded one.

## The client secret file

- `flare serve` reads the file once, at start.
- The file must be a regular file, owned by the user flare runs as or by
  root, not writable by group or others, and 1 to 4,096 bytes long. One
  trailing newline is dropped.
- A symlink is followed, so a container secret mount works.
- A world-readable file is accepted, because container runtimes mount
  secrets that way by default. Mode 0400 is recommended.
- A file that breaks a rule exits with `flare::oidc::secret_unavailable`.
  The message names the path and the rule, and never the content.

## The proxy

flare does not terminate TLS. A reverse proxy in front of it does, and
forwards plain HTTP to `hosted.listen`.

- The proxy must pass the Host header through unchanged. flare refuses a
  request whose Host is not the origin's host with 403
  `request::host`, and under `/api/` with `flare::requests::wrong_host`.
- The proxy must pass the Authorization header of `/api/` requests, and of
  `/flare/usage` requests that ask for JSON, through unchanged and must not
  add one to any request. flare refuses an Authorization header anywhere
  else with 401 `auth::bad_credential`.
- flare reads no `X-Forwarded-*` or `Forwarded` header. The hosted site
  makes no decision on a connection's peer address, because behind the
  proxy every connection comes from the proxy's address.
- Only the proxy may reach `hosted.listen`. Bind it to a loopback or
  private address, or firewall it. A client that reaches it directly
  skips the proxy's rate limits.
- Rate-limit `/auth/oidc/start`, `/auth/oidc/callback` and
  `/api/tokens/exchange` per client at the proxy. flare cannot tell clients apart behind the proxy. It lets 4
  callbacks wait on Google at once. The next 16 callbacks queue for a
  slot in the order they arrived, for up to 10 seconds each, and answer
  503 `server::busy` when the wait runs out. A callback that finds 16
  already queued answers 503 `server::busy` at once. A person's callback
  therefore waits behind the callbacks already queued, and a client that
  keeps more than 20 callbacks open at once can still make sign-ins fail
  until the proxy limits it.
- A request holds none of the 16 in-work slots while its body arrives.
  It takes a slot when the request starts, lets it go while it reads the
  body, for up to 10 seconds, and takes a slot again once the whole body
  has arrived. flare reads at most 8 bodies of routes that need a sign-in
  at once, and at most 2 bodies of `/api/tokens/exchange` and
  `/flare/appearance`, which need none. The next request with a body in a
  full group answers 503 `server::busy` before its body is read. The two
  groups are apart, so slow bodies on the routes that need no sign-in
  cannot keep uploads, publishes and edits out. Without a proxy that
  buffers bodies, one client can keep those two routes answering 503 by
  holding their 2 places with slow bodies.
- flare closes a connection when the client has taken nothing more of a
  reply for 30 seconds, and the rest of that reply is not sent. A client
  that goes on reading, however slowly, keeps its connection.
- flare keeps at most 64 connections open. When 64 are open, each new
  connection waits in the listener's accept queue until one closes, and
  its request is not read until then.
- Run flare behind a proxy that buffers request bodies and replies, as
  nginx does by default. Such a proxy sends flare each body whole and
  takes each reply at once, so a slow client holds only the proxy's
  connection. Without such a proxy one client can hold all 64 connections:
  it opens connections and sends each header block slowly, which holds
  each connection for up to 10 seconds, or it asks for large replies and
  reads a few bytes of each every 30 seconds. Every other client then
  waits in the accept queue. flare offers no limit on connections per
  client, because behind a proxy every connection comes from the proxy's
  address. It sets no minimum transfer rate, which would cut off readers
  on slow networks.
- A callback can take up to 40 seconds: 10 waiting for a slot and 30 in
  work. Keep the proxy's upstream read timeout above that. nginx's
  default is 60 seconds.
- Point the proxy's health check at `/up`, never at `/ready`.

nginx sends its own upstream name as Host unless told otherwise. This
example also limits each client address to 10 requests a minute, counted
together across the sign-in routes and `/api/tokens/exchange`, with a
burst of 10. nginx answers 429 when a client passes that limit.
`limit_req_zone` belongs in the `http` block, which a file in `conf.d` is
included into:

```nginx
limit_req_zone $binary_remote_addr zone=flare_sign_in:10m rate=10r/m;

server {
    listen 443 ssl;
    server_name flare.example.com;
    location /auth/oidc/ {
        limit_req zone=flare_sign_in burst=10 nodelay;
        limit_req_status 429;
        proxy_pass http://127.0.0.1:8080;
        proxy_set_header Host $host;
    }
    location = /api/tokens/exchange {
        limit_req zone=flare_sign_in burst=10 nodelay;
        limit_req_status 429;
        proxy_pass http://127.0.0.1:8080;
        proxy_set_header Host $host;
    }
    location / {
        proxy_pass http://127.0.0.1:8080;
        proxy_set_header Host $host;
    }
}
```

Caddy passes Host through and adds no Authorization header by default.
It streams request bodies to flare unless `request_buffers` is set, and it
buffers replies only in part unless `response_buffers` is set. This example
reads up to 5 MiB of each body and each reply into a buffer, which holds
every request body flare accepts:

```text
flare.example.com {
	reverse_proxy 127.0.0.1:8080 {
		request_buffers 5MiB
		response_buffers 5MiB
	}
}
```

Caddy's documentation does not say what Caddy does with the part of a
reply past the buffer's size. A client that reads a reply larger than
5 MiB slowly may therefore still hold one of flare's connections. Caddy's
documentation advises against both settings for performance reasons.

Stock Caddy has no per-client rate limit, so this example sets none. To
add one, build Caddy with the third-party `rate_limit` module from
`github.com/mholt/caddy-ratelimit` using `xcaddy`, or put a proxy that has
one, such as nginx above, in front of flare.

On fly.io, the edge proxy terminates TLS and passes Host through. Set
`internal_port` to the port of `hosted.listen`, and bind `hosted.listen` to
`0.0.0.0` or `[::]` so the edge can reach it. That address is also
reachable from every other machine in the same fly.io organisation over
its private network, without the edge proxy, so run flare in an
organisation that holds no machine you do not trust. It is not known
whether fly.io's edge proxy buffers request bodies and replies, so it is
not known whether one client can hold flare's connections there with slow
bodies or slow reads. The configuration below sets no per-client rate
limit, so on fly.io flare's callback queue is the only limit on sign-in
requests:

```toml
[http_service]
  internal_port = 8080
  force_https = true

  [[http_service.checks]]
    path = "/up"
```

## More than one process

- Sessions and the keys that seal pending sign-ins live in the table, so any
  number of processes behind one origin honour each other's sessions and
  sign-ins, and a restart or a deploy signs nobody out.
- Shares, login codes and CLI tokens live in the table and the bucket, so
  a restart keeps them.
- The table's TTL deletes expired login codes, CLI tokens with their label
  slots, sessions, old keys, access requests and each person's daily count
  of new access requests. Every read compares the expiry with the
  clock first, so a late deletion changes no answer.

## The table's time-to-live

DynamoDB deletes an item some time after the time in its `expires_at`
attribute, often a few days later, when the table's time-to-live setting
reads that attribute. Login codes, CLI tokens, the label slots that name
each person's latest token, sessions, superseded sealing keys, access
requests and each person's count of new access requests on one UTC day
carry it. A day's count carries the time two days after its day starts.
Each author's count of comments and replies on a flare carries none, and
stays as long as the flare's comments. A CLI token and its label slot carry the token's expiry,
90 days after `flare login` made it, and a revoke or `flare logout` does
not move it. Once DynamoDB deletes them, the table keeps no record that
the token existed or whose it was. An operator who wants a longer record
of who signed in exports the table before then.

- The time-to-live setting on `expires_at` is required. The template turns
  it on. A table made by hand without it deletes nothing, so the person's
  address in each token item stays in the table. Turn it on with:

  ```sh
  aws dynamodb update-time-to-live --table-name <table> \
    --time-to-live-specification Enabled=true,AttributeName=expires_at
  ```

- A token item or a label slot that an earlier build wrote has no
  `expires_at`, so it stays until it is given one. flare does not add it by
  itself. These commands add it once: each token item gets its own
  `expires`, and each label slot gets the run time plus 90 days, which is
  never earlier than the end of the token it names. Run them once every
  server of the site runs the same flare version. Each update writes only
  where `expires_at` is absent, so running the commands twice changes
  nothing, and a slot that a login moves meanwhile keeps the expiry that
  the login wrote. They need `dynamodb:Scan` and `dynamodb:UpdateItem`
  on the table, which the flare policy does not grant, so run them with an
  operator's credentials.

  ```sh
  table=<table>
  names='{"#t": "expires_at", "#e": "expires"}'
  aws dynamodb scan --table-name "$table" --output json \
    --projection-expression 'pk, sk' \
    --filter-expression 'sk = :sk AND attribute_exists(#e) AND attribute_not_exists(#t)' \
    --expression-attribute-names "$names" \
    --expression-attribute-values '{":sk": {"S": "TOKEN"}}' |
    jq -c '.Items[]' |
    while read -r key; do
      aws dynamodb update-item --table-name "$table" --key "$key" \
        --update-expression 'SET #t = #e' \
        --condition-expression 'attribute_exists(#e) AND attribute_not_exists(#t)' \
        --expression-attribute-names "$names"
    done
  ends=$(( $(date +%s) + 90 * 24 * 60 * 60 ))
  aws dynamodb scan --table-name "$table" --output json \
    --projection-expression 'pk, sk' \
    --filter-expression 'begins_with(pk, :pk) AND attribute_not_exists(#t)' \
    --expression-attribute-names '{"#t": "expires_at"}' \
    --expression-attribute-values '{":pk": {"S": "LABELS#"}}' |
    jq -c '.Items[]' |
    while read -r key; do
      aws dynamodb update-item --table-name "$table" --key "$key" \
        --update-expression 'SET #t = :ends' \
        --condition-expression 'attribute_exists(pk) AND attribute_not_exists(#t)' \
        --expression-attribute-names '{"#t": "expires_at"}' \
        --expression-attribute-values "{\":ends\": {\"N\": \"$ends\"}}"
    done
  ```

  The AWS CLI reads every page of a scan before it prints, so each loop
  sees every item. An update that prints `ConditionalCheckFailedException`
  found `expires_at` already written, and the loop goes on to the next
  item.

## Sessions and revocation

- A session expires 12 hours after the last request that extended it. A
  request extends it only when 10 minutes of the 12 hours are used, so a
  busy page costs a few writes an hour. No session lives longer than 7 days
  after sign-in. A person keeps at most 8 sessions; a ninth sign-in ends the
  one that expires first.
- flare checks its `admit` rule on every request made for a signed-in
  person. Under an `emails` rule, a person the list does not name gets 403
  `auth::not_admitted` on a page or `/cli/login`, and 401
  `flare::tokens::sign_in_needed` on an `/api/` route. Their login code
  cannot be exchanged for a token.
- Under a `domain` rule, a credential is admitted only when its
  `admit_domain` equals the rule's domain. A credential without the field
  is refused. A refused session gets the sign-in page, and a refused token
  gets 401 `flare::tokens::sign_in_needed`. When the operator changes the
  rule, every session and token made under the old name is refused, so
  everyone signs in again and runs `flare login` again.
- After the upgrade to flare 0.1.0, everyone on a site with a `domain`
  rule must sign in again and run `flare login` again.
- Under a `domain` rule, a person who leaves the Workspace domain cannot
  sign in again, but their live session can last up to 7 days after
  sign-in. While that session is live, they can still get a flare token
  with `flare login`. That token works until revoked or expired, up to 90
  days after issue.

## Offboarding a person

A browser session lives up to 7 days and a CLI token up to 90 days.
`flare people sign-out` ends both for one person at once. Run these steps
in this order:

1. Suspend or remove the account in the directory, or take the address
   off an `emails` list and restart the server. Behind a sign-in proxy,
   also end the person's session in the proxy. Until then the person can
   sign in again.
2. At once, run `flare people sign-out <person> --config <path> --yes`
   with the config of `flare serve`. `<person>` is the address, or the
   username on a site under `hosted.identity`'s `username_claim`. Without
   `--yes` the command asks "End every session and revoke every token of `<person>`
   on `<origin>`?", which names the site that the config describes.
3. Run the same command again at least 10 minutes after step 2. A
   sign-in that had already started when you suspended the account can
   finish within that time, and the second run ends its session and
   revokes its token.

The command runs these steps:

1. It ends every session whose address or username is the person's,
   whatever entry of an `emails` list the session was made under.
2. It waits 61 seconds and says so on standard error. In that time a
   sign-in or a request that the site admitted before the account was
   suspended lands.
3. It ends the person's sessions again. When it finds one, it warns that
   the account still passes sign-in: check that it is suspended and run
   the command again. Its result then holds `"signed_in_during": true`,
   and the command still exits 0.
4. It deletes every login code of the person, used or not.
5. It revokes every unrevoked token of the person, whatever its expiry.

The server issues a login code only while the browser's session exists,
and writes a token only while the code that bought it exists, each in one
step. So once step 1 has ended a session it issues no code, and once
step 4 has deleted a code it buys no token. A `flare login` that the
person runs during the command fails.

Before step 1 the command reads which kind of name the table records,
addresses or usernames, without writing it. When the config names the
other kind, it stops with `flare::config::identity_changed`, ends no
session and revokes no token; run it with the config of `flare serve`.
With `--yes`, nothing the command prints names the person.

The command prints how many sessions it ended and how many tokens it
revoked. The person's next page asks them to sign in, and their next
`flare` command fails with 401 `flare::tokens::sign_in_needed`. The
command acts on the table that `--config` names, so run it once for each
site. When a store does not answer, it stops with
`flare::stores::unavailable`, whose fields `sessions_ended`,
`signed_in_during` and `tokens_revoked` say what it did before the stop;
run it again, and it finishes the work and counts only what it changed.

The 61-second wait covers the server's default request limits: 30
seconds for a request (`Limits::request_time`), and 10 more for a
sign-in's wait for a slot (`Limits::token_wait`). An app that embeds the
server with a higher `request_time`, or a higher sum of the two, should
wait that long after step 1 of the first list before it runs the
command.

## Deleting a share

The owner runs `flare delete <share>`, which asks before it sends
`DELETE /api/shares/<id>`. The server first marks the share as being
deleted. From then on the share store answers not found for the share
and its versions, so links, the reading page, images, lists, search and
the inbox leave it out, and the usage page counts neither it nor a
response link to or from it. The server then removes the grants, the
versions, the comments, the response links, the access requests, the
owner's entry, every other item whose key names the share, the files
under `files/<share id>/`, and last the share's own item and its mark. It
logs one line, `deleted a share`, that names the share id and the counts,
and no title or address, and counts the metric `SharesDeleted`.

The last of the item steps scans the whole table for items that name the
share. The scan has no time or item limit, so each delete reads the whole
table: about 262,000 read units for each GB the table holds, because the
scan uses consistent reads. A delete that is still running 2 seconds
before the request's limit answers 202 with `"finished": false`, and the
server finishes it after it answers. A delete that ended answers 200 with
`items_deleted`, `files_deleted` and `"finished": true`. Each server
process runs one delete of a share at a time: a request to that process
for a share whose delete is running answers 202 and starts no other. A
request whose delete stopped at a store that did not answer gets 410
`flare::shares::deleting`.

A site's operator deletes any owner's share with `flare delete <share>
--config <path>`, which works on the stores that `hosted.stores` names,
as `flare files sweep` does, and needs no server. Its question names the
share's owner too. Its credentials need the table and bucket actions that
the template's managed policy grants `flare serve`, among them the
table's `Scan` and `DeleteItem` and the bucket's `ListBucket` and
`DeleteObject`. It writes no log line and no metric line; its output
names the share id. Site admins have no delete in the browser.

### A delete that stops

A delete that stops part way, because a store did not answer or the
server stopped, leaves the share's mark, so nobody can read the share. Its
owner reads it as 410 `flare::shares::deleting`, and the same `flare
delete` command finishes it after the question "Finish deleting the share
`<id>`? An earlier delete of it stopped part way." `flare files sweep`
also finishes each delete that was marked at least 30 minutes ago, at
most 100 in one run, oldest first, before it sweeps the files. A delete
the sweep cannot finish keeps its mark and is counted in
`deletes_failed`, and the sweep goes on with the others.

- When `flare serve` stops, such as for a restart or a deploy, it aborts
  every delete still running. Each keeps its mark, and the share stays
  unreadable until its owner runs the command again or the sweep finishes
  it.
- A host that may stop or freeze the process once it has answered, such
  as Lambda, may stop a delete that answered 202 in the same way, with the
  same outcome.
- A file that an upload stored under the share after the delete listed
  the share's files is a file of a share that does not exist, so the
  first `flare files sweep` run at least 30 minutes after the file was
  stored deletes it. Keep the hourly sweep running after deletes. A run
  at least 30 minutes after a delete began also finishes that delete if
  it stopped.

Before you go back to flare 0.1.0, finish every delete that stopped:
wait 30 minutes after the last delete began, then run `flare files sweep`
until a run reports 0 in `deletes_finished`, `deletes_failed` and
`unreadable_marks`. flare 0.1.0 does not know the mark, so it would serve
a share whose delete stopped, with whatever the delete had not yet
removed. The sweep cannot read or finish a mark that it counts in
`unreadable_marks`, and that mark stays, so the count stays above 0. Such
a mark is an item whose partition key is `DELETING`, and its sort key is
`F#` followed by the share's id. Remove the items of its share from the
table by hand before you go back to 0.1.0.

A share whose delete meets an item that flare cannot read keeps its mark,
and every sweep counts it in `deletes_failed` again. To find it, list the
items whose partition key is `DELETING` and run `flare delete <share>
--config <path> --yes` for the share id in each sort key. If the run
fails again while the table and the bucket both answer, the share holds
such an item. Remove that share's remaining items by hand.

### Backups

The template's table keeps point-in-time recovery for 35 days, so a
deleted share can be restored for 35 days. A restore brings back every
share deleted after its restore point.

A point-in-time restore writes a new table and leaves the current table
as it is. Stop every flare process that uses the current table before
you compare the two tables. Two kinds of share must then be deleted
again in the restored table before flare uses it:

- A share whose item (partition key `SHARE#<id>`, sort key `META`) is in
  the restored table and not in the current table. Its delete finished
  after the restore point.
- A share whose mark is in the current table and not in the restored
  table. A mark is an item whose partition key is `DELETING` and whose
  sort key is `F#` followed by the share's id. Its delete began after the
  restore point and has not finished.

For each, run `flare delete <share> --config <path> --yes` with a config
that names the restored table. A share created after the restore point
is not in the restored table, so the command answers
`flare::shares::not_found` for it, and it needs nothing more. A share
whose mark is in both tables needs nothing either, because the sweep
finishes its delete. The restored table has a new name, so the
command's credentials need the same table actions on it that the
template's managed policy grants on the current table. The `deleted a
share` and `a delete of a share stopped` log lines, and the output of
each `flare delete --config` run, name most of these shares. No line
names a share whose delete began in a process that was killed or frozen,
or whose mark got no answer from the table, so use the two tables to
find every one.

The template's bucket keeps no object versions, so a deleted file is
gone at once. An operator who turned versioning on for the bucket should
expire noncurrent versions after one day.

## The domain name

- flare sets only `__Host-` cookies, which are bound to its exact host. A
  site that signs people in through a proxy reads the proxy's cookie, whose
  scope the proxy sets.
- Serve flare on a name whose parent domain has no untrusted subdomains.
  A sibling host can set many cookies on the parent domain and push every
  request past the header size limit.
- A page that loads flare's own scripts carries the script policy, which
  adds `script-src 'self'` to the hosted policy, so the page runs only
  scripts this site serves. The reading page, the Inbox and Shared by me
  load them; the no-access page, the compare page and the usage page load
  only the header menus' script. Both policies have `connect-src 'self'`, which limits
  the requests a page makes to this site's origin. A share's image file
  carries `default-src 'none'; sandbox`, and an SVG logo carries
  `default-src 'none'; style-src 'unsafe-inline'; sandbox`, so neither
  loads or runs anything. The content host's replies carry their own
  policies: an uploaded page may run its inline scripts but has
  `connect-src 'none'`, and a refusal loads nothing.
- Every reply carries `Strict-Transport-Security: max-age=63072000`, so a
  browser that has visited uses HTTPS for two years.
