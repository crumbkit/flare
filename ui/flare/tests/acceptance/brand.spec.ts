import AxeBuilder from "@axe-core/playwright";
import { type BrowserContext, expect, type Locator, type Page, test } from "@playwright/test";
import { signIn } from "./session.ts";

// A signed-in reader in a real browser against an Acme-branded flare-server
// with memory stores, as crates/flare-server/tests/server/brand.rs starts
// it behind a TLS front, so the browser keeps the `__Host-` cookies the
// server sets. That test shares one flare with the reader and passes the
// server's https origin, the reader's session cookie and the flare's id.
// The reader sees the brand's name, logo and site links (in a Links menu
// on a phone), opens the appearance menu under their initials, and
// chooses Dark, Light and System in turn. In each theme the page passes
// axe, colour contrast with the brand's accent included. On the reading
// page, on the compare page of the flare's two versions, and on the
// no-access page that carol, who has no access, gets for the same flare,
// each menu closes with Escape and when focus leaves it, and still opens
// and closes when its script does not load. On a phone every item of an
// open menu lies inside the screen.
function setting(name: string): string {
  const value = process.env[name];
  if (value === undefined || value === "") throw new Error(`${name} is not set`);
  return value;
}

const origin = setting("FLARE_JOURNEY_ORIGIN");
const readerCookie = setting("FLARE_JOURNEY_COOKIE");
const strangerCookie = setting("FLARE_JOURNEY_STRANGER_COOKIE");
const flare = setting("FLARE_JOURNEY_FLARE");
const path = `/s/${flare}`;

/** The pages whose header menus the journey checks, and whose session opens each. */
const pages = [
  { name: "reading page", path, cookie: readerCookie },
  { name: "compare page", path: `${path}/compare?from=1&to=2`, cookie: readerCookie },
  { name: "no-access page", path, cookie: strangerCookie },
];
/** The name of the appearance cookie, which the server sets. */
const APPEARANCE = "__Host-flare_appearance";

async function axe(page: Page): Promise<string[]> {
  const report = await new AxeBuilder({ page }).analyze();
  return report.violations.flatMap((violation) =>
    violation.nodes.map(
      (node) => `${violation.id}: ${node.target.join(" ")}: ${node.failureSummary ?? ""}`,
    ),
  );
}

/** Whether the page is drawn at a phone's width, where the Links menu shows. */
function onPhone(page: Page): boolean {
  return (page.viewportSize()?.width ?? 0) <= 640;
}

/** The page's background colour, which the theme's tokens set. */
async function background(page: Page): Promise<string> {
  return page.evaluate(() => getComputedStyle(document.body).backgroundColor);
}

/** The appearance cookie the browser keeps, if any. */
async function kept(context: BrowserContext) {
  const jar = await context.cookies(origin);
  return jar.find((cookie) => cookie.name === APPEARANCE);
}

/**
 * Chooses `name` from the appearance menu and waits for the browser to
 * follow the 303 back to the page and load it, stylesheet included. The
 * 303 returns to the URL the page already has, so waiting for that URL
 * alone can end on the old document; the next `load` event is the new
 * one's. The test checks the cookie in the browser's jar, because WebKit
 * does not show a reply's Set-Cookie header to Playwright.
 */
async function choose(page: Page, name: string) {
  await page.locator("summary.who").click();
  const menu = page.locator("details.appearance .menu");
  await expect(menu).toBeVisible();
  await expect(menu.getByText("Signed in as")).toBeVisible();
  const posted = page.waitForResponse(
    (response) =>
      response.url() === `${origin}/flare/appearance` && response.request().method() === "POST",
  );
  const loaded = page.waitForEvent("load");
  await menu.getByRole("button", { name }).click();
  const reply = await posted;
  expect(reply.status()).toBe(303);
  await loaded;
  await page.waitForURL(`${origin}${path}`);
}

/**
 * The key that moves focus to the next item. WebKit, like Safari, skips
 * links on Tab and reaches them with Option-Tab.
 */
function nextKey(browserName: string): string {
  return browserName === "webkit" ? "Alt+Tab" : "Tab";
}

/** The two header menus: the summary that opens each and its items. */
function menus(page: Page): { name: string; details: Locator; trigger: Locator }[] {
  const appearance = page.locator("details.appearance");
  const all = [{ name: "appearance", details: appearance, trigger: appearance.locator("summary") }];
  if (!onPhone(page)) return all;
  const links = page.locator("details.links-menu");
  return [{ name: "links", details: links, trigger: links.locator("summary") }, ...all];
}

/** Whether `details` is open. */
async function isOpen(details: Locator): Promise<boolean> {
  return details.evaluate((element: HTMLDetailsElement) => element.open);
}

test.beforeEach(async ({ context }) => {
  await signIn(context, origin, readerCookie);
});

test("a reader sees the brand and chooses dark, light and system appearance", async ({
  page,
  context,
}, info) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(message.text());
  });

  await page.goto(`${origin}${path}`);
  await expect(page).toHaveTitle("Release notes for 0.9 - Acme Research");
  const brand = page.locator("header .brand");
  await expect(brand).toContainText("Acme Research");
  const logo = brand.locator("img.logo:visible");
  await expect(logo).toHaveCount(1);
  expect(await logo.evaluate((image: HTMLImageElement) => image.naturalWidth > 0)).toBe(true);
  expect((await logo.boundingBox())?.height).toBe(24);

  const links = page.getByRole("navigation", { name: "Site links" });
  if (onPhone(page)) {
    await expect(links).toBeHidden();
    await page.getByText("Links", { exact: true }).click();
    const menu = page.locator("details.links-menu .menu");
    await expect(menu.getByRole("link", { name: "Handbook" })).toBeVisible();
    await expect(menu.getByRole("link", { name: /Status/ })).toHaveAttribute("target", "_blank");
    await page.getByText("Links", { exact: true }).click();
  } else {
    await expect(links.getByRole("link")).toHaveCount(3);
    await expect(
      links.getByRole("link", { name: /^Status\s*, opens in a new tab$/ }),
    ).toHaveAttribute("rel", "noopener noreferrer");
    await expect(page.locator("details.links-menu")).toBeHidden();
  }
  expect(await axe(page)).toEqual([]);
  const system = await background(page);

  await page.locator("summary.who").click();
  await expect(page.getByRole("button", { name: "System" })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  expect(await axe(page)).toEqual([]);
  await page.locator("summary.who").click();

  await choose(page, "Dark");
  const darkCookie = await kept(context);
  expect(darkCookie?.value).toBe("dark");
  expect(darkCookie?.httpOnly).toBe(true);
  expect(darkCookie?.secure).toBe(true);
  expect(darkCookie?.sameSite).toBe("Lax");
  expect(darkCookie?.path).toBe("/");
  const year = 365 * 24 * 60 * 60;
  const left = (darkCookie?.expires ?? 0) - Date.now() / 1000;
  expect(Math.abs(left - year)).toBeLessThan(600);
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  const darkBackground = await background(page);
  await page.locator("summary.who").click();
  await expect(page.getByRole("button", { name: /Dark/ })).toHaveAttribute("aria-pressed", "true");
  expect(await axe(page)).toEqual([]);
  await page.locator("summary.who").click();

  await choose(page, "Light");
  expect((await kept(context))?.value).toBe("light");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  const lightBackground = await background(page);
  expect(lightBackground).not.toBe(darkBackground);
  expect(await axe(page)).toEqual([]);

  await choose(page, "System");
  expect(await kept(context)).toBeUndefined();
  await expect(page.locator("html")).not.toHaveAttribute("data-theme", /.*/);
  expect(await background(page)).toBe(system);
  const expected = info.project.use.colorScheme === "dark" ? darkBackground : lightBackground;
  expect(system).toBe(expected);
  expect(errors).toEqual([]);
});

for (const shown of pages) {
  test(`on the ${shown.name}, Escape closes each menu and returns focus to the button that opened it`, async ({
    page,
    context,
    browserName,
  }) => {
    await signIn(context, origin, shown.cookie);
    await page.goto(`${origin}${shown.path}`);
    for (const { name, details, trigger } of menus(page)) {
      await trigger.focus();
      await page.keyboard.press("Enter");
      expect(await isOpen(details), `${name} opens`).toBe(true);
      await page.keyboard.press("Escape");
      expect(await isOpen(details), `${name} closes from its button`).toBe(false);
      await expect(trigger, name).toBeFocused();

      await page.keyboard.press("Enter");
      await page.keyboard.press(nextKey(browserName));
      await expect(details.locator(".menu :is(a, button)").first(), name).toBeFocused();
      await page.keyboard.press("Escape");
      expect(await isOpen(details), `${name} closes from an item`).toBe(false);
      await expect(trigger, name).toBeFocused();
    }
  });

  test(`on the ${shown.name}, tabbing past a menu's last item closes the menu`, async ({
    page,
    context,
    browserName,
  }) => {
    await signIn(context, origin, shown.cookie);
    await page.goto(`${origin}${shown.path}`);
    for (const { name, details, trigger } of menus(page)) {
      await trigger.focus();
      await page.keyboard.press("Enter");
      const items = details.locator(".menu :is(a, button)");
      const count = await items.count();
      for (let index = 0; index < count; index += 1)
        await page.keyboard.press(nextKey(browserName));
      await expect(items.last(), name).toBeFocused();
      await page.keyboard.press(nextKey(browserName));
      expect(await isOpen(details), `${name} closes when focus leaves it`).toBe(false);
      await expect(items.last(), name).toBeHidden();
    }
  });

  test(`on the ${shown.name}, each menu still opens and closes when its script does not load`, async ({
    page,
    context,
  }) => {
    await page.route("**/flare/assets/menus-*.js", (route) => route.abort());
    await signIn(context, origin, shown.cookie);
    await page.goto(`${origin}${shown.path}`);
    for (const { name, details, trigger } of menus(page)) {
      await trigger.click();
      await expect(details.locator(".menu"), name).toBeVisible();
      expect(await isOpen(details), `${name} opens`).toBe(true);
      await trigger.click();
      expect(await isOpen(details), `${name} closes`).toBe(false);
    }
  });
}

test("every item of an open menu lies inside the screen", async ({ page }, info) => {
  const width = page.viewportSize()?.width ?? 0;
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto(`${origin}${path}`);
    for (const { name, details, trigger } of menus(page)) {
      await trigger.click();
      const menu = details.locator(".menu");
      await expect(menu).toBeVisible();
      const parts = [menu, ...(await menu.locator("a, button, .lab, .id").all())];
      for (const part of parts) {
        const box = await part.boundingBox();
        if (box === null) throw new Error(`${name}: a part of the open menu has no box`);
        const text = ((await part.textContent()) ?? "").trim().split("\n")[0];
        expect(box.x, `${name} ${text}: left edge`).toBeGreaterThanOrEqual(0);
        expect(box.x + box.width, `${name} ${text}: right edge`).toBeLessThanOrEqual(width);
      }
      await page.screenshot({ path: info.outputPath(`${name}-menu-open-${width}-${scheme}.png`) });
      await trigger.click();
    }
  }
});
