# The usage page

A hosted site can serve `/flare/usage`, a page of counts read from the
site's table: how many documents, versions, people who shared, comments,
responses and teams the site holds, and how many documents were shared in
each of the last 12 complete weeks. The page follows artboards 28 to 33 of
the signed Flare page mockups. It is off unless the config turns it on.

## Turning it on

```json
{
  "hosted": {
    "stores": { "region": "eu-west-1", "table": "flare-shares", "bucket": "flare-files" },
    "usage": { "readers": "admins" },
    "admins": ["ana@example.com", "ben@example.com"]
  }
}
```

- `hosted.usage` set to `{"readers": "signed in"}` opens the page to
  everyone who can sign in to the site.
- A site whose admit rule is `anyone` admits every verified account, so
  `flare serve` refuses `"signed in"` there and the page needs `"admins"`.
  The refusal reads: `hosted.usage readers "signed in" would show the usage
  page to anyone, because admit is anyone; set readers to "admins".`
- `hosted.usage` set to `{"readers": "admins"}` opens it only to the people
  `hosted.admins` lists.
- `hosted.admins` lists 1 to 100 people, as addresses under the email
  identifier kind and as usernames under the username kind.
- The page counts the table, so `hosted.usage` needs `hosted.stores`.
- `flare serve` refuses a config that breaks one of these rules with
  `flare::config::invalid` and names the key. The refusal never repeats a
  value from the config.

With `hosted.usage` left out, a request to `/flare/usage` gets exactly
the answer an unknown path gets, with any method, `Accept` header, session
cookie or bearer token.

## What the page shows

- "Counted at 21:05 UTC on 13 December 2026.", the time of the count.
- **Documents**: every flare in the table.
- **Versions published**: every version of every flare.
- **People who have shared a document**: the people who own a flare.
- **Documents shared with everyone signed in**: the flares with the
  `everyone` grant.
- **Comments**: the comments that are not deleted.
- **Responses**: the flares that respond to another flare.
- **Teams**: the active teams. A site whose teams come from a teams
  document has no teams in the table, so its page leaves this count out.
- A chart and a table of the last 12 complete weeks, Monday to Sunday in
  UTC: the documents first shared that week and the people who shared
  them.

No count names a person, a document or a team. The page carries the
hosted site's header, with the deployment's brand and the appearance menu
under the reader's initials, as [reading.md](reading.md#appearance)
describes. It loads only the small menus script.

`Accept: application/json` answers the same counts as a `UsageReport`,
which `schema/flare-api.schema.json` describes. Its `teams` value is null
when the page leaves the Teams count out.

## Reading the counts from an agent

An agent reads the JSON with the token that `flare login` gave it, sent as
`Authorization: Bearer <token>`, in place of a browser's session cookie:

```sh
curl -H "Authorization: Bearer $FLARE_TOKEN" \
     -H "Accept: application/json" https://flare.example.com/flare/usage
```

- A request with no token answers 401 `auth::sign_in_needed`.
- The token is checked as every `/api/` route checks it. An unknown,
  expired or revoked token, or one whose owner the site no longer admits, answers the same 401 `flare::tokens::sign_in_needed` problem
  document as the `/api/` routes, with `flare login <origin>` as its
  recovery, and counts one `TokensRefused`, as on those routes
  ([metrics.md](metrics.md)).
- Under `readers: admins`, a token whose owner is not in `hosted.admins`
  answers 403 `usage::admins_only`, and nothing is read.
- A request with a token that does not ask for JSON answers 401
  `auth::bad_credential`, as any other page does for an Authorization
  header. The HTML page is for browsers with a session cookie.
- When the page is off, a request with a token gets the not-found answer
  too.

## Reads and limits

- A count reads the whole table with one paginated DynamoDB Scan, one
  request per 1 MB of the table. It reads at most 500,000 items and stops
  after 20 seconds. Past either limit the count fails.
- Each server process keeps the outcome of its last count, the counts or
  a failure, for one hour. A page view or a Retry within that hour reads
  nothing from the table.
- When the kept outcome is older than one hour, the next view starts a
  new count. A process runs one count at a time. While it runs, the view
  that started it and every view or Retry click that arrives after it get
  the kept counts at once, and start no second count. The first view after
  the count finishes gets the new counts. Only when the process has no
  counts yet does a view wait for the count, up to its 20-second limit.
  A waiting view gives back its request slot (`Limits::in_work`, 16 by
  default) before it waits and does not take it back to draw the page, so
  other pages keep their request slots however many views wait. At most
  16 views wait at once (`Limits::usage_waiters`), because each holds its
  connection while it waits and the server has 64 (`Limits::connections`).
  The next view answers 503 `server::busy` at once, so other pages
  keep their connections too.
- A count runs to its end or to its 20-second limit even when the view
  that started it is closed or reloaded, and its outcome is kept for one
  hour as usual. So reloading the page during a slow count starts no new
  Scan. A server that stops ends a running count before it exits.
- A count that fails keeps the earlier counts, which the page shows with
  their own time. It logs one warning, "a usage count failed", whose
  `limit` field names what it hit: `store`, `deadline` or `items`. A
  store that did not answer also logs its own warning with the DynamoDB
  error code.
- The Scan is eventually consistent, so a count can miss a write made in
  the second before it.
- The page writes nothing.

The site's IAM policy needs `dynamodb:Scan` on the table.
`infra/flare-stores.template.json` grants it.

## Refusals

| Request | Answer |
| --- | --- |
| The page is off | What any unknown path answers: 404 `request::not_found` to a GET with no credential, 401 `auth::bad_credential` to one with a bearer token |
| No session and no token | 401 `auth::sign_in_needed` with the sign-in link, as on every hosted page |
| A CLI token asking for JSON that is unknown, expired or revoked | 401 `flare::tokens::sign_in_needed`, as on the `/api/` routes |
| A CLI token on a request that does not ask for JSON | 401 `auth::bad_credential`, as on every page |
| Signed in, under `readers: admins`, and not in `hosted.admins` | 403 `usage::admins_only`, "Only this site's admins can see the usage page." Nothing is read. |
| The process has no kept count and 16 views already wait for the first one | 503 `server::busy`, "The server is busy. Try again." at once |
| The count fails and the process has no kept count | 503 `usage::unavailable` with a Retry link to `/flare/usage`, and a title that names the limit the count hit |

The failure's title, on the page and in the JSON problem document, is one
of these:

- A store did not answer: "The usage counts could not be read, because a
  store did not answer. Try again later."
- The count passed 20 seconds: "The usage counts could not be read,
  because counting took longer than 20 seconds. Try again later."
- The count passed 500,000 items: "The usage counts could not be read,
  because the stores hold more than 500,000 items, the most one count
  reads. Try again later."

## What the page does not count

Page views, sign-ins and refusals are not counted here. They stay in the
server's metric lines, which [metrics.md](metrics.md) describes.
