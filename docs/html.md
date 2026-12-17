# HTML shares

An HTML share holds one HTML file of at most 4 MiB that the reader's browser
runs in a sandboxed frame. flare stores the file unchanged.

## Upload

- `flare share page.html` sends a multipart form. The `share` part names
  `"format": "html"` with an empty `content`, and the `html` part holds the
  file.
- The body limit is `upload_bytes` plus 64 KiB for the form's framing, so a
  file of exactly 4 MiB is admitted. A form with no `html` part keeps the
  `upload_bytes` limit.
- The file must be non-empty UTF-8. Refusals are 422 `flare::shares::invalid`
  for an empty file, 413 `flare::html::too_large` and 422
  `flare::html::not_utf8`.
- JSON with `"format": "html"` is refused with 415 `flare::html::needs_form`.
- A share keeps its kind. A version of another kind is refused with 422
  `flare::versions::kind_changed`.
- A site with no `hosted.content_origin` refuses the upload with 422
  `flare::html::no_content_host`.
- `GET /api/shares/<id>` for an HTML share answers an empty `content`, so
  `flare show` prints the format `html` and a line that says the reading
  page shows the file in a sandboxed frame, in place of the Markdown.

## Reading

- `/s/<id>` mints a view token for the signed-in reader and shows
  `<iframe sandbox="allow-scripts" referrerpolicy="no-referrer" allow="">`
  whose source is `<content origin>/v/<token>`. The frame has no
  `allow-same-origin`, so the page runs in an opaque origin of its own.
- The page's Content-Security-Policy gains `frame-src <content origin>`.
- All HTML shares use the one content origin. There are no per-share hosts.

## Content host

- It answers `GET /v/<token>` and `/up`. A request for any other path gets
  404, and a request with any other Host gets 403 `request::host`.
- The request must send `Sec-Fetch-Dest: iframe`, or it gets 403
  `content::not_framed`.
- The token is AES-256-GCM sealed under a key derived from flare's sealing
  key. It holds the share, the version and the viewer, lives 600 seconds and
  can be used more than once. An unknown or forged token gets 404, an expired
  one gets 410.
- Each request checks that the viewer may still read the share. A revoked
  viewer, a missing version and a missing file all get the same 404.
- The reply is `text/html; charset=utf-8` with `nosniff`, `Cache-Control:
  private, no-store`, `Referrer-Policy: no-referrer`, a `Permissions-Policy`
  that gives an empty allowlist to each of 20 features, such as `camera=()`
  and `sync-xhr=()`, `X-DNS-Prefetch-Control: off`,
  `Cross-Origin-Opener-Policy: same-origin`, `Strict-Transport-Security`,
  and a Content-Security-Policy that begins `sandbox allow-scripts` with
  `default-src 'none'`, inline script and style, `data:` images and fonts,
  `connect-src 'none'` and `frame-ancestors <site origin>`. No current
  browser offers a control that a server can send to stop the page's
  scripts from opening WebRTC peer connections, so that route stays open.
  Through it an uploaded page can tell its author's server that it was
  opened, when, and from which address. A `preconnect` link in the page
  can tell the author's server the same. A `dns-prefetch` link can tell
  the author's DNS server that the page was opened and when, and the
  address of the reader's DNS resolver. Chromium has been reported not to
  apply the Content-Security-Policy to these two links, and it is not
  known whether current versions of Chromium apply it. Chromium's DNS-prefetching design
  document says that `X-DNS-Prefetch-Control: off` applies only to
  hyperlinks and not to a `dns-prefetch` link, so the reply's header may
  not stop such a link.
  It sets no cookie and no CORS header, and reads no cookie.
- The access log names the route `/v/{token}`, never the token.
- The key store is read on every token mint and open, with no cache.
