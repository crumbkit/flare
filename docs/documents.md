# The rendered document of a share

`GET /api/shares/<id>/document` answers one version of a share as the
reading page shows it. The reading page shows the HTML of this answer, from
the same code, so a front end that uses the route shows the same document.

## The request

- `?version=<n>` names a version. Without it, the answer is the latest
  version.
- The route takes a bearer token (see [tokens.md](tokens.md)), or the
  session cookie of a page on flare's own origin, which the browser marks
  with `Sec-Fetch-Site: same-origin`.
- The route admits exactly the readers that the reading page admits: the
  owner, an admin, a reader, a member of a team the share is granted to,
  and anyone signed in when the share is granted to everyone.

```text
$ curl -H "Authorization: Bearer $TOKEN" \
    "https://flare.example.com/api/shares/<id>/document?version=2"
```

## The answer

A Markdown version answers its HTML:

```json
{
  "share": "4f1c2a9b7d3e4f60a1b2c3d4e5f60718",
  "title": "Sailings",
  "version": 2,
  "latest": 3,
  "cursor": "fc1.AAAAAAAAACo",
  "document": { "format": "markdown", "html": "<p>Two sail.</p>\n" }
}
```

A version that is an uploaded HTML file answers only its format in
`document`, with no file and no address of one:

```json
{
  "share": "4f1c2a9b7d3e4f60a1b2c3d4e5f60718",
  "title": "Plan",
  "version": 1,
  "latest": 1,
  "cursor": "fc1.AAAAAAAAACo",
  "document": { "format": "html" }
}
```

- `version` is the version that `document` holds, and `latest` is the
  share's newest version.
- `cursor` is the activity cursor at the time of the answer. Send it to
  `PUT /api/seen/<id>` once the document is shown, and the reader's Inbox
  counts what comes after it as new (see [inbox.md](inbox.md)). The answer
  has no `cursor` when the activity store does not answer.
- Every answer has `Cache-Control: no-store`, because the reader's access
  can end at any time.
- `RenderedDocument` in `schema/flare-api.schema.json` describes the
  answer.

## Refusals

| Answer | When |
| --- | --- |
| 400 `flare::requests::bad_query` | `version` is not a whole number from 1 |
| 401 `flare::tokens::sign_in_needed` | The request has no valid token or session, or the site's admit rule does not name the person |
| 403 `flare::requests::wrong_origin` | The request has a session cookie and does not come from a page on flare's own origin |
| 404 `flare::shares::not_found` | The share does not exist, the caller may not open it, or it has no such version. The answer is the same for each, also on a site whose reading page offers to ask the owner for access |
| 422 `flare::documents::too_large` | The version renders to more than 4 MiB of HTML |
| 503 `flare::shares::unavailable` | A store did not answer. Ask again |

## Showing the HTML

- Insert only the `html` that this route answers. flare escapes the
  author's text and writes every tag itself, so the HTML holds no script,
  form or frame. Raw HTML in the Markdown shows as text. This holds only
  for HTML as this route wrote it.
- Escape `title` before you put it in a page. It is plain text.
- Send a Content-Security-Policy that forbids inline script. It must allow
  inline styles, because a drawn diagram uses them.
- The HTML brings no style sheet. Its tables and diagrams sit in
  `<div class="scroll">`, which needs `overflow-x: auto`. The button
  `[data-copy]` of a code block is hidden, and flare's own script shows it.
  The colours of a diagram are CSS variables whose names start with
  `--limu-`.
- A link that the author wrote as a relative path is relative to
  `/s/<id>` on flare's origin. A page at another address resolves it
  against that address before it shows the link.

### Images

An image's `src` is a path on flare's origin, such as
`/api/shares/<id>/versions/2/files/<file>`. A page on flare's own origin
loads it with the reader's session cookie. A page elsewhere has no such
cookie, so it loads each image itself:

1. Parse the HTML into a document that loads nothing, such as the one
   `DOMParser` makes.
2. For each `img[src^="/api/shares/"]`, fetch the path from flare's origin
   with the bearer token.
3. Replace `src` with an object URL of the answer, and then insert the HTML
   into the page.

flare sends no CORS headers, so a page on another origin asks its own
server to make these requests.

### Uploaded HTML

The answer for an uploaded HTML file holds neither the file nor an address
of it. flare's content host serves the file only to a frame on the reading
page, so a page elsewhere links to `/s/<id>?version=<n>` on flare's origin.
[html.md](html.md) describes the content host.
