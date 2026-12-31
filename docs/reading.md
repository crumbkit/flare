# The reading page

A hosted flare shows a Markdown share at `/s/<id>` to a signed-in reader
whom the share's owner granted it to, and to the owner. The page follows
artboard 01 of the signed Flare mockup. `?version=<n>` shows an older
version. A share that is missing, a share the reader may not open, a version
that does not exist and a share that is not Markdown all give the same
not-found page, so a reader cannot tell them apart. When the share store
does not answer, the page is a 503 with a Retry link.

## What the server writes

The server renders the Markdown itself, and the page is complete before any
script runs. Raw HTML in the Markdown shows as text. The rendered Markdown
sits in `<div class="rendered">` after the page's own banner, line and
title, and `GET /api/shares/<id>/document` answers the same HTML (see
[documents.md](documents.md)).

- A fenced block whose language is `mermaid` and whose first word is one of
  `flowchart`, `graph`, `sequenceDiagram`, `stateDiagram`, `classDiagram`,
  `erDiagram`, `gantt` or `pie` becomes a figure, and the server draws the
  diagram in it as SVG (see [Diagrams](#diagrams)). Any other Mermaid block,
  including one that starts with a `%%{init}%%` directive, with front
  matter or with `stateDiagram-v2`, shows as code.
- Every other code block shows its language and a Copy button.
- A table scrolls sideways in its own box when the screen is narrower than
  the table.
- A paragraph that starts with "Figure", a number and a full stop, such as
  "Figure 1. What happens to one sailing", and comes directly after a
  diagram, table or code block at the top level of the document, becomes
  that block's caption. Any other paragraph stays a paragraph.

## Versions

- On a share with more than one version, the version in the line above the
  title is a picker. It lists every version, newest first, marks the one
  shown and labels the latest "latest". The latest links to `/s/<id>` and
  each other version to `/s/<id>?version=<n>`. A share has at most 100
  versions, and the list scrolls past 12.
- A version older than the latest carries a banner above that line: "You
  are reading version 2. The latest is version 4." Its links are "Read the
  latest" and, on a Markdown share, "Compare with the latest".
- `/s/<id>/compare?from=<a>&to=<b>` compares the Markdown source of two
  versions word by word, from the older to the newer whichever order the
  query names them in. Removed words are struck through and added words
  underlined, and the page counts the words added and removed. More than
  three unchanged paragraphs in a row fold into one line that opens to show
  them, and an unchanged title heading at the top stays outside the fold.
  A form of two selects picks another pair.
- The comparison stops after 500 ms, or when more than 5,000 runs of words
  changed. The page then compares whole lines, says "These versions differ
  too much to compare word by word, so changes are shown by line", and
  still counts the words.
- When `from` and `to` name the same version, the page says so and compares
  nothing. A query without one `from` and one `to`, each a number of 1 or
  more, a version above the latest, a refused or missing share and an HTML
  share give the reading page's not-found page. When the share store does
  not answer, the page is a 503 with a Retry link.
- The picker is a `<details>` element and the compare form is a GET form,
  so neither needs a script, and the compare page loads none.

## Diagrams

flare-server draws each diagram with limu-rs 0.2.1, a Rust port of a
Mermaid renderer, so the page shows it with no script. limu's drawing
differs from the one Mermaid or another Mermaid tool shows the author: its
layout places nodes differently, and its edge labels and attributes are
12 px where node labels are 14 px.

- The drawing is laid out for the 820 px article column, with text measured
  as IBM Plex Sans at 14 px. Text outside ASCII is measured with one average
  width, so its box can be a little too wide or too narrow.
- Flowcharts, graphs and state diagrams have right-angle edges. Class and
  ER diagrams keep limu's own edges.
- limu draws no link, image or icon that a diagram asks for, and no
  script.
- One drawing serves light and dark: limu writes its colours as `--limu-*`
  CSS variables, and the stylesheet sets them from flare's colour tokens in
  each scheme. Colours that a diagram's own `style` or `classDef` lines set
  stay as written in both schemes.
- A screen reader hears the drawing named by the diagram's `accDescr`, or
  its `accTitle` when it has no `accDescr`. Without either, the drawing is
  named by its caption, or by its type, such as "flowchart diagram". Write
  an `accDescr` that says what the diagram shows, so the reader does not
  hear the caption twice.
- A drawing wider than the column shrinks until its smallest text would
  fall under 10.5 px, and from there scrolls sideways in its box, which
  takes keyboard focus.
- A diagram limu cannot parse keeps its source in view, followed by "Flare
  could not draw this diagram:" and limu's message. The other diagrams on
  the page still draw. To fix it, change or simplify the source and share
  a new version.
- A diagram whose source is over 50,000 bytes, Mermaid's own limit, shows
  as its source with a note that it is too long to draw. limu never lays
  it out. To show it, split it into smaller diagrams.
- The server renders the page and its diagrams again on each view, away
  from the threads that answer requests. A page that takes longer than the
  request's 30 seconds answers 503 `server::deadline`. The render goes on
  to its end after that answer, and its result is dropped.

## The foot

Below the article, the page's foot says "Shared with Flare". When the
config sets `hosted.get_flare` (`docs/hosting.md`) and the reader owns no
share, the foot also holds a Get Flare link that opens that address in a
new tab, with `rel="noopener noreferrer"` and the accessible name "Get
Flare, opens in a new tab". The owner of the share never sees the link,
and a reader who owns one or more shares does not see it either. The link
has no dismiss control, and flare stores nothing about it. Whether the
reader owns a share is read from the share store on each page view, which
adds one read for a reader who is not the owner when the address is set.
When that read fails, the page shows the note without the link and the
server logs a warning. On a screen 640 px wide or narrower, the note and
the link stack and the link is 44 px tall.

## Appearance

The reader's initials at the right of the header of the reading page, the
Inbox, Shared by me, the no-access page, the compare page and the usage
page open a menu, a `<details>` element that needs no script. Each of
those pages loads the small menus script, which closes the open menu and
the Links menu on Escape, returning focus to the summary, and when focus
leaves the menu; the no-access page, the compare page and the usage page
load no other script. The
initials' menu says "Signed in as" with the reader's address and offers
three choices: System, Light and Dark. The chosen one is marked with a
tint, a tick and `aria-pressed="true"`; with no choice made, System is
marked.

Each choice is a submit button of one form that posts `appearance` and
`back`, the page's own path and query, to `POST /flare/appearance`:

- `light` or `dark` sets the cookie `__Host-flare_appearance` to that
  value with `Path=/`, `Max-Age` of one year, `SameSite=Lax`, `HttpOnly`
  and `Secure`. Like every cookie the hosted site sets, its `__Host-`
  prefix binds it to the site's exact host. `system` clears it. The route
  then answers 303 to `back`.
- `back` must be a local path of at most 2,048 bytes that starts with one
  `/` and holds no control character; anything else, such as
  `https://evil.example/` or `//evil.example`, returns to `/`.
- A post from another origin is refused with 403 `request::origin`, as
  every hosted form post is. An `appearance` other than `system`, `light`
  or `dark`, none, or two is refused with 400 `request::bad_query`, and no
  cookie is set.

Every flare page, refusal pages included, marks its root
`<html data-theme="light">` or `"dark"` from the cookie, and leaves it
unmarked for System, when the page follows `prefers-color-scheme` as
before. A cookie holding any other value is ignored. The stylesheet
applies the dark tokens on a dark system unless the page is marked light,
and whenever it is marked dark; Shiki's dark colours and the diagrams
follow the same rule.

The cookie holds only a display choice, so it is not signed: the server
accepts only `light` and `dark`, and keeps nothing per reader. It expires
after a year, after which the page follows the system again. The local
`flare serve` site has no header with initials, so it shows no menu.

## The comment count and the comments section

The line under the header ends with the comment count, as a link to the
comments section. It counts as the section's heading does, such as "2
comments, 1 reply", "1 comment" or "No comments": every reply that is not
deleted, and every top-level comment that is not deleted or that still has
such a reply. When the comment store does not answer, the page leaves the
count out.

Below the article, the comments section follows artboards 01 to 07 of the
comment parts mockup. It lists every comment on the share with its replies,
oldest first, each author as their identifier with its initials, and each
time in the reader's own time zone, such as "21 Nov, 16:02", or "just now"
for a post from the last minute. Under each top-level comment is a one-line
reply field, and under the thread is the field for a comment on the whole
page. A reply has no reply field. In the page field Enter adds a line and
Ctrl or Command with Enter sends; in a reply field Enter sends. Leaving the
page with unsent text asks first.

- While the comments load, the section says "Loading comments".
- When the comment routes give no answer or a server error, the section says
  so and offers Retry. When they refuse the reader (403 or 404), it says the
  reader no longer has access and names the owner, and when the session has
  ended (401) it asks the reader to reload the page to sign in again. Neither
  offers Retry. Once the thread has loaded, a later refetch that fails, such
  as the one after each send, keeps the thread and every draft as they are.
- A send with no answer keeps the text and offers Retry, which sends the
  draft again with the same key, so the server stores it once. Every other
  failure keeps the text, says why and offers Copy text with no Retry: the
  reader lost access (403 or 404), the flare already holds 2,000 comments
  and replies (409), the session ended (401), or the text holds a control
  character the server does not store (400). The last one names the first
  such character by its code point and its position in characters, such as
  "the control character U+0007 at character 5", and editing the text lets
  the reader send it again.
- After a send, the post joins its thread, the field empties and keeps
  focus, and a screen reader hears "Comment sent" or "Reply sent".
- An edited comment shows its current text with no edited mark, a deleted
  reply is left out, and a deleted comment stays only while it still has
  replies. Its card keeps its place above them and shows "Its author deleted
  this comment." in muted italic type, with no author or time, and its reply
  field is labelled "Reply" with the placeholder "Write a reply.". Editing and
  deleting from the page are not built yet.
- New comments from other readers show only after a reload.

The server writes only the section's heading and "Loading comments". When
the comments script never runs, a line saying the comments did not load
shows after ten seconds.

## The response count and the responses section

A share made with `flare share <file> --re <id>` responds to the flare it
names. Between the article and the comments, the responses section follows
artboard 04 of Flare mockup v2. It lists the responses newest first, 50 at
a time, with Show more for the next 50. Each row shows the response's title
as a link to its page, its format, its owner, the version of this flare it
responded to, each other flare it responds to that the reader can open, the
time it responded and its comment count. Under the list is the command that
responds to this page, with a Copy button.

A reader sees a response only when they can open both the response and this
page, and nothing hints at one they cannot open. Every version's page lists
every response, each labelled with the version it named.

The line under the header gains the response count beside the comment
count, as a link to the section. The server counts the first page of 50,
so the count says "50+ responses" when more follow, because counting every
response would open each one. To count, the server checks that the reader
can open each response and reads nothing else of it. A page with no response the reader can open
has no count and no section. When the response store does not answer, the
page shows no count and keeps the section, whose script tries again and
offers Retry. An uploaded HTML page has no responses section yet.

The script reads `GET /api/shares/<id>/responses?before=<cursor>&limit=<n>`
with the session cookie. A cursor names one flare and a position, so a
cursor from another flare is refused with `flare::responses::bad_cursor`. A
call reads the links in batches of up to 100, checks that the caller can
open each response, and reads at most 1,000 links; when hidden responses
fill those, the page is short, its summary reads "More responses may
follow" when it has no row, and it names the cursor where the next call
reads on.

## What the scripts do

Every page loads the comments script, and a page with code also loads the
reading script, so a page without code never fetches Shiki. Diagrams need
no script. A page that loads a script has a Content-Security-Policy that
adds `script-src 'self'` to the hosted policy, whose `connect-src 'self'`
lets the comments section call `/api/comments` with the session cookie.
The scripts come from `ui/flare`, which Vite builds; flare-server embeds the
built files and serves them at `/flare/assets/<file>` with a cache of one
year. The comments script parses every answer with zod in its jitless mode,
because the policy has no `'unsafe-eval'`.

- Shiki colours code with GitHub Light and GitHub Dark. Five theme colours
  that fall below a 4.5:1 contrast on the code background are replaced with
  darker or lighter GitHub colours.
- The server writes each date in UTC, such as "21 Nov 2026" on the reading
  page, the uploaded page's caption and Shared by me, and "21 November
  2026" on the no-access page and the flare command's confirmation page.
  The menus script, which each of those pages loads, writes each date again
  in the reader's own time zone in the same form. Without scripts a reader
  sees the UTC date. The usage page names UTC and keeps its times in UTC.

### Languages

Shiki colours these languages, each loaded only when a page has a block in
it. A block in any other language stays plain and keeps its label.

| Language | Fence names |
| --- | --- |
| Bash | `bash`, `sh`, `shell`, `zsh` |
| CSS | `css` |
| Diff | `diff` |
| Go | `go` |
| HTML | `html` |
| JavaScript | `javascript`, `js` |
| JSON | `json` |
| Markdown | `markdown`, `md` |
| Python | `python`, `py` |
| Rust | `rust`, `rs` |
| SQL | `sql` |
| Swift | `swift` |
| TOML | `toml` |
| TypeScript | `typescript`, `ts` |
| YAML | `yaml`, `yml` |

To add a language, add one line to `ui/flare/src/languages.ts` and one row
here.

## Fonts

The stylesheet that flare-server serves declares IBM Plex Sans and
JetBrains Mono with `@font-face`. The Latin subset of each family's variable
font sits in `crates/flare-server/fonts/` with its SIL Open Font License
file, and `/flare/assets/<name>` serves it as `font/woff2` with the same
year-long immutable cache as the script files. Each name ends with the first
8 hex digits of the file's SHA-256, so a new font file needs a new name and a
matching `@font-face` rule in `docs.rs`. The page's policy allows fonts only
from its own origin, so a font host is never asked.

## Building without Node

Cargo builds flare without Node. When `ui/flare/dist` holds no bundle, the
build script warns, pages show plain, uncoloured code, and the comments
section never loads. Diagrams are still drawn. To build
the bundle, run `pnpm install` and `pnpm run build` in `ui/`. With
`FLARE_REQUIRE_UI=1`, a missing bundle fails the build, and so does a
bundle that lacks a file or holds an empty one.
CI's reading job and the Release workflow set it. Any other build that will
serve readers, such as one for a hosted deployment, must set it itself;
without it, Cargo only warns and the reading pages load no script.

A test fails when any built file is over 5 MB, because AWS Lambda, which
serves the hosted site, refuses a response over 6 MB; the remedy is to split
the chunk in `ui/flare/vite.config.ts`.

## Acceptance journey

CI's `reading` job builds the bundle, runs a flare-server test that writes
artboard 01's sample share as a reader sees it into the directory that
`FLARE_READING_SAMPLE` names, and then runs the Playwright journey in
`ui/flare/tests/acceptance` in light, in dark and at 390 px wide. The
journey fails on any policy violation, console error or axe violation, and
saves a screenshot of each run.

The comments journey, `ui/flare/tests/acceptance/comments.spec.ts`, needs a
running server. The flare-server test
`a_reader_comments_and_replies_in_a_browser_and_sees_both_after_a_reload`
starts the hosted server with memory stores, shares artboard 01's sample
with a reader who signed in through the test provider, and, when
`FLARE_COMMENTS_JOURNEY` names `ui/flare`, runs the journey against it with
the reader's session cookie. In light, in dark and at 390 px wide, the
reader posts a comment and a reply, reloads and sees both, and the journey
checks the Tab order, axe and the policy. CI's `reading` job runs it after
installing Chromium.
