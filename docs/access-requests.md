# Access requests

On a hosted site whose config sets `hosted.no_access` to `"ask_owner"`, a
signed-in person who opens a flare they cannot read can ask its owner for
access. The pages follow artboards 16 to 22 of the signed Flare page
mockups. Without the setting, or with `"not_found"`, that person gets the
same not-found page as a missing flare, byte for byte, and nothing is
written.

## What the person without access sees

- `/s/<id>` of a flare that exists, for a signed-in person with no grant,
  answers 403 with the heading "You cannot open this flare", the line "A
  flare is at this link, but it is not shared with you." and the button
  "Ask the owner for access". The page shows no title and no owner.
- The button posts a form to `POST /s/<id>/access`, which stores the
  request and answers 303 back to `/s/<id>`. The page then says "Your
  request for access was sent on 13 December 2026." with the date of the
  request, and shows no button while the request lives.
- A second press, from the same page or an old tab, writes nothing, and the
  page keeps the first request's date.
- A request lives 30 days. After that the page shows the button again.
- When the store does not answer, the page answers 503 with "Your request
  may not have been sent. Try again." and the button. A retry writes
  nothing more if the first request was stored.
- A missing flare and a malformed id still get the not-found page.
- One person makes at most 20 new requests in one UTC day, across every
  flare. The 21st press that day writes nothing and answers 429 with "You
  have asked for access to 20 flares today, the most in one day. You can
  ask again tomorrow." and no button. A press on a flare whose request
  still lives is not a new request and does not count. The owner sees
  nothing of a refused press.

The request carries no message. Flare sends no email or chat notice.

## What the owner sees

- The owner's reading page of the flare shows an "Asked for access" line
  under the share line, naming who asked, newest first. Readers and share
  admins never see it.
- `flare requests` lists the live requests on every flare the owner owns,
  newest first, at most 100, each with the `flare grant` command that
  answers it. Its `asked` column shows how long ago each request was made,
  such as `3d`, and its JSON holds the time in RFC 3339 UTC. `--json`,
  `--long` and `--fields` work as in the other commands.
  `GET /api/access-requests` answers the same requests without the
  command.
- Each grant command quotes the flare's id and the requester's address so
  that sh, bash, zsh and fish each read each value as one word, because an
  address may hold characters such as `$`, `|` or a backtick.
  `flare requests` builds the command from the id and the address that the
  server sent.
- Sign-in refuses an address that holds a comma, because
  `flare grant --with` splits its value on commas, so a line naming
  `everyone,a@corp.example` would grant `everyone`. `flare requests`
  applies the same rule: when the server sends an id that is not a flare's
  id, or a requester that is neither an email address nor a username, it
  prints no list and fails with `flare::network::bad_answer`.
- Granting access does not remove a request. The request drops out when it
  expires after 30 days.

## Refusals

| Request | Answer |
| --- | --- |
| `POST /s/<id>/access` without the site's own `Origin` and `Sec-Fetch-Site: same-origin` | 403 `request::origin`. Nothing is written. |
| `POST /s/<id>/access` with no session | 401 with the sign-in link, as on every hosted page |
| `POST /s/<id>/access` for a missing flare, a malformed id, or a flare the caller can already open or owns | 404 `shares::not_found`. Nothing is written. |
| `POST /s/<id>/access` on a site without `"ask_owner"` | 404 `shares::not_found`. Nothing is written. |

## What is stored

Each request is two items in the share table, one under the flare and one
under its owner. Each holds the flare's id, the owner, the person who
asked and the time they asked, and carries `expires_at` 30 days later, so
DynamoDB's time-to-live deletes it. Flare also hides an expired item that
the time-to-live has not yet deleted. The flare-aws README gives the item
keys.

The same write raises a count of the person's new requests that UTC day,
one item per person and day that holds the person's id and the number.
It carries `expires_at` two days after the day starts, so the
time-to-live deletes it after about two days. The in-memory store keeps no
count and counts the requests it holds.

## Reads and limits

- A person without access who opens the flare makes one read of their own
  request.
- A press makes one conditional write of the flare's item, one write of
  the owner's item and one conditional write of the day's count, in one
  transaction.
- The owner's reading page reads the owner's requests newest first and
  keeps those on the flare. It stops at the first expired request or once
  it holds 101, so it reads at worst every live request of the owner.
- `flare requests` reads the owner's 101 newest requests to fill a page of
  100 and say whether more exist.
- Each stored request counts once in the metric `AccessRequests`
  ([metrics.md](metrics.md)). A press that finds a request already waiting
  is not counted. A press refused at the day's limit counts once in
  `LimitsReached` with the `Reason` `access_limit`.
