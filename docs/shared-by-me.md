# Shared by me

A signed-in person opens `/mine` on a hosted site to see the flares they
shared. The page follows artboards 01 to 07 of the signed Flare page
mockups. The header of the reading page, of the Inbox and of this page
links to it beside the Inbox link.

## What the page shows

- The heading "Shared by me" and the line "You have shared N flares.",
  where N counts every flare the person owns.
- The flares they own, newest first by the time each was first shared, 50
  to a page. A new version does not move a flare, because the list orders
  by first share.
- On each row, the title linked to `/s/<id>`, the format (Markdown or
  HTML), "version N" for the latest version, and "first shared" with the
  date.
- "Show the next 50" under the list while more flares follow. It links to
  `/mine?after=<cursor>`, where the cursor is the share cursor that
  `GET /api/shares?scope=mine` also issues. The last page has no link.
- For a person who owns no flare, "You have not shared a flare yet." and
  the command `flare share <file> --with <address>`, with no count line.

The server draws the whole page, so the page has no loading state. Its
only script is the header menus' script.

## Reads and limits

One page view makes one read of the person's owned list from the share
store. An owner holds at most 500 flares (`MAX_SHARES_PER_OWNER`), so the
list runs to at most 10 pages, and the one read gives both the page and
the count. The page writes nothing.

## Refusals

| Request | Answer |
| --- | --- |
| No session | 401 with the sign-in link, as on every hosted page |
| A query other than one `after` value, a malformed cursor, or a cursor of the shared-with-me list | 400 `request::bad_query`, "This list link is out of date", with a link to the first page. Nothing is read. |
| The share store does not answer | 503 `shares::unavailable` with a Retry link to the same URL |
| A signed-in person with no person of the deployment's kind | 404 `request::not_found` |
| A site without the share API | 404 `request::not_found` |
