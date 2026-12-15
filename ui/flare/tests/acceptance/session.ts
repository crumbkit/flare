import type { BrowserContext } from "@playwright/test";

// The journeys that sign a person in reach flare-server over https through
// a TLS front, as the server's journey tests start it, so the browser keeps
// the server's `__Host-` cookies like a reader's browser does. WebKit on
// Linux drops a Cookie header given as an extra request header, so the
// session cookie goes in the browser's jar.

/** Puts the session cookie `pair`, such as `__Host-flare_session=<token>`, in `context`'s jar for `origin`. */
export async function signIn(context: BrowserContext, origin: string, pair: string) {
  const at = pair.indexOf("=");
  if (at < 1) throw new Error("the session cookie is not a name=value pair");
  await context.addCookies([
    { name: pair.slice(0, at), value: pair.slice(at + 1), url: `${origin}/` },
  ]);
}
