import type { BrowserContext } from "@playwright/test";

// A journey signs a person in one of two ways, by the scheme its server
// answers on. A `__Host-` cookie cannot be set for an http origin, so the
// journeys on plain http send the session cookie as a request header
// (`signInOverHttp`). The access request journey reaches flare-server over
// https through a TLS front, so the browser keeps the server's `__Host-`
// cookies as a reader's browser does, and its session cookie goes in the
// browser's jar (`signInOverHttps`).

/**
 * Signs `context` in to the site at the http `origin` with the session
 * `cookie`.
 *
 * The extra header reaches every request in Chromium and every
 * `page.request` call. WebKit on Linux does not apply it to a navigation,
 * so in WebKit a route also adds the cookie to each request the page makes
 * to the site's origin. Another origin, such as an HTML file's content
 * host, reads no cookie.
 */
export async function signInOverHttp(context: BrowserContext, origin: string, cookie: string) {
  await context.setExtraHTTPHeaders({ Cookie: cookie });
  if (context.browser()?.browserType().name() === "webkit") {
    await context.route(`${origin}/**`, async (route) => {
      const response = await route.fetch({
        headers: { ...route.request().headers(), cookie },
      });
      await route.fulfill({ response });
    });
  }
}

/** Puts the session cookie `pair`, such as `__Host-flare_session=<token>`, in `context`'s jar for the https `origin`. */
export async function signInOverHttps(context: BrowserContext, origin: string, pair: string) {
  const at = pair.indexOf("=");
  if (at < 1) throw new Error("the session cookie is not a name=value pair");
  await context.addCookies([
    { name: pair.slice(0, at), value: pair.slice(at + 1), url: `${origin}/` },
  ]);
}
