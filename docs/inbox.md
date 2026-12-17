# Flare Inbox

A signed-in reader opens `/inbox` on a hosted site to see every flare shared
with them, newest activity first, and what is new on each since they last
opened it. The hosted site's `/` leads there when the site serves the share
API. The page follows artboard 05 of the signed Flare mockup v2, with one
agreed difference: its header has no Search link, because the Search page
does not exist yet. Its header links to the Shared by me page
([shared-by-me.md](shared-by-me.md)). A reading page's header shows a
plain Inbox link with no count, so a page view never pays for the Inbox's
reads.

## What the Inbox lists

`Flares::inbox` (crates/flare-core/src/flares/inbox.rs) reads the caller's
shared-with-me list, which holds each share granted to the caller directly
or through a team they belong to. A share open to everyone signed in is left
out. The list holds at most the 500 most recently granted shares
(`MAX_LISTED`). When more are granted, the call answers `more: true` and the
page says that only those 500 show and that `flare search` finds older ones.

After the list, the Inbox reads the caller's active teams once for the whole
call. For each share it then checks the caller's standing again with
`Shares::still_readable`, which reads the caller's grant and, when the
caller holds none, the share's grants. A share the caller lost since the list
was read, by a revoke or by leaving the team, is left out. The listed share
is not read a second time. It then reads:

- the latest version, only when the share has more than one, for the time it
  was published;
- the share's newest 51 comments and replies (`MAX_COUNTED`), with
  `CommentStore::latest`;
- the newest 32 index entries of the caller and of each team the share was
  granted to them through, with `ResponseStore::latest_visible`. An entry
  whose response the caller owns is passed over with no read. Of the others,
  at most 2 are checked, newest first, until one opens to the caller
  (`RESPONSES_CHECKED`). An entry names a response its reader could open when
  it was written, so the first check normally answers;
- the share's response links, with `ResponseStore::of_response`, when the
  caller owns any share, to name the caller's flares this one responds to.

At most 16 shares' reads run at once (`MAX_READS_AT_ONCE`). A row's activity
time is the latest of the grant, the share's creation, its latest version,
its newest comment that is not deleted and the newest response the caller can
open. Rows sort by that time, newest first, then by id.

Any read that fails fails the whole call with 503
`flare::inbox::unavailable`. The Inbox never shows a row as seen because a
read did not answer.

### What is new

A row is new when one of these holds, in this order of precedence, and its
chip says which:

| Chip | When |
| --- | --- |
| new share | The caller has no seen marker on the flare. |
| new response | A response the caller can open, owned by someone else, was indexed after the marker's position. |
| N new comments | Comments or replies by someone else, among the newest 51 and not deleted, were posted after the marker's position. Past 50 the chip says 50+. |
| new version | The flare's latest version is newer than the marker's version. |

The caller's own comments and responses never make a row new. A row with
nothing new shows its comment count, written 50+ past 50.

In `GET /api/inbox`, a row's `new` is an object tagged by `kind`: `share`,
`response`, `comments` or `version`. Only `comments` has a second field,
`count`, which counts the new comments and replies to 51, as in
`{"kind":"comments","count":3}`. A row with nothing new has no `new`.

### Read budget

A store read here is one store call, such as one DynamoDB `GetItem` or
`Query`. The figures below are counted by the tests in
crates/flare-core/tests/inbox.rs, which run the Inbox over stores that count
their calls.

The call itself makes 4 reads for a caller in no team: the caller's teams for
the list, the caller's grants, the caller's own shares, and the caller's
teams again for the checks. Each team the caller belongs to adds 3 more: its
state twice and its grants. The seen markers add one batch read per 100
shares.

A typical row costs 4 reads: the share in the list, the caller's grant, the
comments and the caller's index entries. A row adds one read for the
response links when the caller owns any flare, one for its latest version
when it has more than one, one for the index of each team it reached the
caller through, and the checks of responses. A check of a response the
caller can open directly costs 2 reads, and one the caller opens through a
team or cannot open costs 3. With 500 shares granted directly, never republished and with no
responses, one call makes 2,004 reads, or 2,504 when the caller owns a flare.

The worst case at 500 shares is 7,100 reads. It is a caller in 32 teams
(`MAX_TEAMS_JOINED`), each share granted only through one of them,
republished, and with at least 2 index entries of responses the caller can
no longer open: 100 reads for the call and 14 for each row. The same shares
granted directly cost 6,004. Two limits bound it: the list holds at most 500
grants, so a share granted through many teams leaves room for fewer rows,
and a row checks at most 2 responses.

The worst case exceeds the 2,500 reads per call that the Inbox was designed
for. Reaching 2,500 needs store reads of many shares and many grants in one
batch, which the stores do not offer yet.

The cost of a read on DynamoDB depends on the item's size. A version read
holds the whole document, up to 256 KiB, and a comments read holds up to 51
comments of up to 8,000 characters each. Nothing here measures the latency
of these reads on DynamoDB or Lambda.

## The routes

| Route | Body | Answer | Credential |
| --- | --- | --- | --- |
| `GET /api/inbox` | none | `InboxList { items, more }` | A bearer token, or the page's session cookie |
| `PUT /api/seen/<flare>` | `SeenMarker { cursor, version }` | The marker held after, as a `SeenMarker` | A bearer token, or the page's session cookie |

Both routes take the session cookie only under the comment routes' headers:
`Sec-Fetch-Site: same-origin` on every request, and for the `PUT` the exact
Origin and `Content-Type: application/json`. Any other cookie request is
refused with 403 `flare::requests::wrong_origin`
(crates/flare-server/src/hosted.rs). The
contract types live in crates/flare-contract/src/inbox.rs.

A seen write for a flare the caller cannot open answers 404
`flare::shares::not_found`, the same body a missing flare answers. A
malformed cursor answers 400 `flare::activity::bad_cursor`. A seen store
that does not answer gives 503 `flare::markers::unavailable`.

## The page

The server writes the page's header, its heading and a loading line
(crates/flare-server/src/handlers/inbox.rs). The Inbox entry script
(ui/flare/src/inbox.tsx) reads `GET /api/inbox` once and draws, in place of
the loading line:

- the summary, such as "7 flares are shared with you. 3 have something
  new.";
- the filters All, New and Responses to mine, each with its count, which
  filter the rows in the page with no further read;
- the rows, 50 at a time, with Show more for the next 50;
- the count of new rows beside the header's Inbox link, hidden while
  nothing is new.

A row shows the title linked to the flare's reading page, the format, the
owner, "shared with you" or "shared with team:<name>", the latest version,
and "responds to your <title>" for each flare of the caller's that it
responds to. The headless core (ui/headless/src/inbox/) holds the state,
the filters and the words, and ui/react's `useInbox` binds them.

When the script never runs, a line saying the Inbox did not load shows after
ten seconds. When the read fails, the page says Flare did not answer and
offers Retry. When the session ended, it says to reload the page.

## Seen markers

A seen marker records the activity position and the version of a flare that
one reader's page showed when they last opened it. The Inbox reads the
reader's markers to decide which rows are new.

| State | Entered when | Leaves to | Stored |
| --- | --- | --- | --- |
| absent | Always, until the reader's page sends its first mark for the flare | seen | Nothing. The Inbox shows the row as a new share. |
| seen | `PUT /api/seen/<flare>` from a reader who can open the flare | seen, with a larger position or version | `SEEN#<reader id>` / `F#<flare id>` holding the position, the version and the time of the write. |

A mark never moves a marker back: a write whose position and version are
both at or below the stored ones changes nothing, and a write that raises
one of them keeps the larger of each (`SeenMark::merged`). The server takes
a position above the current head as the head, and a version above the
flare's latest as the latest. Nothing in this change deletes a marker.
Share deletion and the erase command owe that. A revoked grant leaves the
marker unused, because the Inbox lists only shares the reader can open.

The reading page reads the head of the activity sequence before its other
reads and writes it, the flare and the version it shows on its body's
`data-seen-*` attributes (crates/flare-server/src/reading.rs). The seen
entry script (ui/flare/src/seen.ts) sends them once the page has loaded. So
a flare stops being new however the reader reached its page: from the
Inbox, a link or the CLI. A page whose head read failed names no marker and
loads no seen script.

The memory store keeps markers in a map (`MemorySeenStore`). The DynamoDB
store (crates/flare-aws/src/dynamodb/seen.rs) reads the item and writes the
merged marker in one transaction that applies only while the item still
holds what was read, or is still absent. A read of many flares is a
consistent batch read of 100 keys at a time (`MAX_SEEN_BATCH`). Both pass
the contract suite in crates/flare-core/src/contract/seen_store.rs.

### Crash points

1. The page loads and its mark request never arrives. The marker keeps its
   old values and the row stays new; the next open writes it.
2. A mark's outcome is unknown. The write is a conditional update that
   keeps the larger values, so a repeat gives the same marker.
3. Two marks for one flare race, such as two tabs. Each conditional update
   keeps the larger position and version, so the marker ends at the largest
   of both.
4. The access check passes and the grant is revoked before the write. The
   marker is written for a flare the reader can no longer open; the Inbox
   never lists that flare, so the marker is unused.

### Invariants

- A marker's position never exceeds the head of the activity sequence at
  the time of its write.
- A marker's position and version never decrease.
- A marker is read only by its reader's own Inbox call and returned only to
  that reader's own seen write. No route returns it to the flare's owner or
  to anyone else, so Flare has no read receipts.
- A failed marker read fails the Inbox call with 503; it never shows a row
  as seen.

## Failure paths

| Step | What fails | State left | Recovery |
| --- | --- | --- | --- |
| Inbox read | Any store read | 503 `flare::inbox::unavailable`; the page offers Retry | Retry |
| Seen write | No answer or 5xx | The row stays new | The next open writes it |
| Seen write | Flare refused or missing | 404, the missing-flare body | None |
| Seen write | Position above the head, or below the marker | Taken as the head; an older mark changes nothing | None |
| Seen write | Outcome unknown | Written or not | A repeat gives the same marker |
| Page script | The bundle fails to load | The shell says the Inbox did not load | Reload |
