import type { BrowserContext } from "@playwright/test";

/**
 * Signs `context` in to the site at `origin` with the session `cookie`.
 *
 * A `__Host-` cookie cannot be set for an http origin, so the journeys send
 * the session cookie as a request header. The extra header reaches every
 * request in Chromium and every `page.request` call. WebKit on Linux does
 * not apply it to a navigation, so in WebKit a route also adds the cookie
 * to each request the page makes to the site's origin. Another origin, such
 * as an HTML file's content host, reads no cookie.
 */
export async function signIn(context: BrowserContext, origin: string, cookie: string) {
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
