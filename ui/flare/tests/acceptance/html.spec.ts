import { type BrowserContext, expect, type Page, test } from "@playwright/test";

// A signed-in reader opens an uploaded HTML share. The reading page frames
// the file from the content host in a sandbox without allow-same-origin.
// The file is a Compliance page that `flightdeck compliance build` wrote
// (tests/fixtures/compliance/compliance.html): one file that runs its own
// scripts and loads nothing outside itself. A flare-server test in
// crates/flare-server/tests/server/html.rs starts the server, uploads the
// file and gives the origin, the reader's session cookie and the share's id.
// After the file draws, the test runs probes as the file's own script: it
// reads cookies, fetches from the site, posts a message to the reading page
// and navigates its own frame to an outside origin. Two more uploaded pages,
// which the same flare-server test writes, try to leave the frame without a
// script: one holds a plain link, a `target="_blank"` link and a `download`
// link, and the other a `<meta http-equiv="refresh">`. Every one of them
// points at FLARE_JOURNEY_OUTSIDE, an origin that is neither the site nor
// the content host.
function setting(name: string): string {
  const value = process.env[name];
  if (value === undefined || value === "") throw new Error(`${name} is not set`);
  return value;
}

const origin = setting("FLARE_JOURNEY_ORIGIN");
const cookie = setting("FLARE_JOURNEY_COOKIE");
const share = setting("FLARE_JOURNEY_SHARE");
const links = setting("FLARE_JOURNEY_LINKS");
const refresh = setting("FLARE_JOURNEY_REFRESH");
const outside = setting("FLARE_JOURNEY_OUTSIDE");

/**
 * The features of the content host's Permissions-Policy that a Chromium
 * build the journey runs does not recognise: the Linux build has no
 * `bluetooth` and the macOS headless shell has no `web-share`. The list
 * keeps both for the builds that offer them.
 */
const platformFeatures = ["bluetooth", "web-share"];

/**
 * Whether `text` is the warning Chromium logs for a name in the content
 * host's Permissions-Policy that it does not recognise, other than a
 * platform feature. Such a name fails the journey.
 */
function unrecognisedFeature(text: string): boolean {
  const prefix = "Error with Permissions-Policy header: Unrecognized feature: ";
  if (!text.startsWith(prefix)) return false;
  return !platformFeatures.some((feature) => text === `${prefix}'${feature}'.`);
}

/**
 * Collects Content-Security-Policy violations, logged errors and
 * unrecognised Permissions-Policy features in every frame.
 */
async function watch(page: Page): Promise<{ violations: string[]; errors: string[] }> {
  const violations: string[] = [];
  const errors: string[] = [];
  await page.exposeFunction("reportViolation", (text: string) => violations.push(text));
  await page.addInitScript(() => {
    document.addEventListener("securitypolicyviolation", (event) => {
      const report = Reflect.get(window, "reportViolation");
      if (typeof report === "function") {
        report(`${event.effectiveDirective} blocked ${event.blockedURI}`);
      }
    });
  });
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error" || unrecognisedFeature(message.text())) {
      errors.push(message.text());
    }
  });
  return { violations, errors };
}

/**
 * Sends the reader's session cookie with every request for the site origin.
 * A `__Host-` cookie cannot be set for an http origin, so the test sends
 * the cookie itself. Chromium applies extra headers to every request.
 * WebKit on Linux does not apply them to a navigation, so the test adds the
 * cookie to requests for the site origin there. The content host is another
 * origin and reads no cookie.
 */
async function signIn(context: BrowserContext, browserName: string): Promise<void> {
  if (browserName === "webkit") {
    await context.route(`${origin}/**`, async (route) => {
      const response = await route.fetch({
        headers: { ...route.request().headers(), cookie },
      });
      await route.fulfill({ response });
    });
  } else {
    await context.setExtraHTTPHeaders({ Cookie: cookie });
  }
}

/** Every request for the outside origin, from any page of the context. */
function outsideRequests(context: BrowserContext): string[] {
  const reached: string[] = [];
  context.on("request", (request) => {
    if (request.url().startsWith(outside)) reached.push(request.url());
  });
  return reached;
}

/** The addresses of every frame of `page` but the reading page itself. */
function frameUrls(page: Page): string[] {
  return page
    .frames()
    .filter((each) => each !== page.mainFrame())
    .map((each) => each.url());
}

test("an uploaded Compliance page draws in the sandboxed frame with no policy violation", async ({
  page,
  context,
  browserName,
}) => {
  await signIn(context, browserName);
  const { violations, errors } = await watch(page);

  await page.goto(`${origin}/s/${share}`);
  const frame = page.locator("iframe");
  await expect(frame).toHaveAttribute("sandbox", "allow-scripts");
  await expect(frame).toHaveAttribute("referrerpolicy", "no-referrer");
  const inner = page.frameLocator("iframe");
  await expect(inner.getByText("6 checks fail in 3 repositories")).toBeVisible();

  // Drawing the file breaks no policy of its own.
  expect(violations).toEqual([]);
  expect(errors).toEqual([]);

  const content = page.frames().find((each) => each !== page.mainFrame());
  if (content === undefined) throw new Error("the page has no frame");
  expect(new URL(content.url()).origin).not.toBe(origin);
  // The sandbox gives the file an opaque origin that reaches no cookie.
  expect(await content.evaluate(() => window.origin)).toBe("null");
  const cookieRead = await content.evaluate(() => {
    try {
      return document.cookie;
    } catch (error) {
      return error instanceof Error ? error.name : "thrown";
    }
  });
  expect(cookieRead).toBe("SecurityError");
  const reached = await content.evaluate(async (target) => {
    try {
      // biome-ignore lint/style/noRestrictedGlobals: the probe is the frame's own script trying to reach flare
      const reply = await fetch(`${target}/api/shares?scope=mine`);
      return String(reply.status);
    } catch {
      return "blocked";
    }
  }, origin);
  expect(reached).toBe("blocked");

  // The one violation after the file drew is the probe's own request.
  await expect
    .poll(() => violations)
    .toEqual([`connect-src blocked ${origin}/api/shares?scope=mine`]);
  violations.length = 0;

  // A message from the file to the reading page changes nothing there:
  // the reading page registers no message listener.
  // The test's own listener, added after any of the page's, records when
  // the message has been handled.
  const before = await page.content();
  await page.evaluate(() => {
    window.addEventListener("message", () => Reflect.set(window, "probeMessaged", true));
  });
  await content.evaluate(() => {
    window.parent.postMessage({ probe: "message" }, "*");
  });
  await page.waitForFunction(() => Reflect.get(window, "probeMessaged") === true);
  expect(await page.content()).toBe(before);
  expect(page.url()).toBe(`${origin}/s/${share}`);

  // The file's script navigates its own frame to an outside origin. The
  // frame's sandbox allows that, so the reading page's frame-src, which
  // names only the content host, is what stops it. No request reaches the
  // outside origin and the frame never shows it. WebKit leaves the frame on
  // the content host; Chromium blocks the navigation by putting its own
  // error page in the frame.
  const host = new URL(content.url()).origin;
  const reachedOutside: string[] = [];
  page.on("request", (request) => {
    if (request.url().startsWith(outside)) reachedOutside.push(request.url());
  });
  const navigated: string[] = [];
  page.on("framenavigated", (each) => {
    if (each !== page.mainFrame()) navigated.push(each.url());
  });
  await content.evaluate((target) => {
    window.location.href = `${target}/?data=probe`;
  }, outside);
  await expect.poll(() => violations).toEqual([`frame-src blocked ${outside}`]);
  const landed = () => frameUrls(page);
  if (browserName === "chromium") {
    await expect.poll(landed).toEqual(["chrome-error://chromewebdata/"]);
  } else {
    expect(landed().map((url) => new URL(url).origin)).toEqual([host]);
  }
  expect(reachedOutside).toEqual([]);
  expect(navigated.filter((url) => url.startsWith(outside))).toEqual([]);
  expect(page.url()).toBe(`${origin}/s/${share}`);
});

test("a plain link and a meta refresh in an uploaded page send no outside request", async ({
  page,
  context,
  browserName,
}) => {
  await signIn(context, browserName);
  const reached = outsideRequests(context);
  const { violations, errors } = await watch(page);

  // The links page draws its own text, and drawing it breaks no policy.
  await page.goto(`${origin}/s/${links}`);
  const inner = page.frameLocator("iframe");
  await expect(inner.getByText("The links page draws its own text.")).toBeVisible();
  expect(violations).toEqual([]);
  expect(errors).toEqual([]);
  const content = page.frames().find((each) => each !== page.mainFrame());
  if (content === undefined) throw new Error("the page has no frame");
  const host = new URL(content.url()).origin;

  // A click on a plain link navigates the frame itself, which the sandbox
  // allows. The reading page's frame-src names only the content host, so
  // the browser refuses the navigation before it sends a request.
  await inner.locator("#plain").click();
  await expect.poll(() => violations).toEqual([`frame-src blocked ${outside}`]);
  if (browserName === "chromium") {
    await expect.poll(() => frameUrls(page)).toEqual(["chrome-error://chromewebdata/"]);
  } else {
    expect(frameUrls(page).map((url) => new URL(url).origin)).toEqual([host]);
  }
  expect(reached).toEqual([]);
  violations.length = 0;

  // The refresh page asks the browser to load the outside page at once.
  await page.goto(`${origin}/s/${refresh}`);
  await expect.poll(() => violations).toEqual([`frame-src blocked ${outside}`]);
  expect(frameUrls(page).some((url) => url.startsWith(outside))).toBe(false);
  expect(reached).toEqual([]);
  expect(page.url()).toBe(`${origin}/s/${refresh}`);
});

test("a blank target and a download link in an uploaded page do nothing", async ({
  page,
  context,
  browserName,
}) => {
  await signIn(context, browserName);
  const reached = outsideRequests(context);
  const opened: string[] = [];
  context.on("page", (each) => opened.push(each.url()));
  const saved: string[] = [];
  page.on("download", (download) => saved.push(download.url()));
  const { violations } = await watch(page);

  await page.goto(`${origin}/s/${links}`);
  const inner = page.frameLocator("iframe");
  await expect(inner.getByText("The links page draws its own text.")).toBeVisible();

  // The sandbox has no allow-popups and no allow-downloads, so the browser
  // opens no window and saves the `data:` file nowhere. Chromium refuses
  // that download in the sandbox; WebKit follows the `data:` link as a
  // navigation of the frame, which the reading page's frame-src refuses. A
  // browser follows the download link to the outside origin as a
  // navigation too, and frame-src refuses it. That link is clicked last as
  // the marker: once its refusal arrives, the browser has handled the
  // clicks before it.
  await inner.locator("#blank").click();
  await inner.locator("#download").click();
  await inner.locator("#download-outside").click();
  const refused = [`frame-src blocked ${outside}`];
  if (browserName === "webkit") refused.unshift("frame-src blocked data");
  await expect.poll(() => violations).toEqual(refused);
  expect(opened).toEqual([]);
  expect(saved).toEqual([]);
  expect(context.pages()).toEqual([page]);
  expect(reached).toEqual([]);
  expect(page.url()).toBe(`${origin}/s/${links}`);
});
