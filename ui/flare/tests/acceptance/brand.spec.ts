import AxeBuilder from "@axe-core/playwright";
import { type BrowserContext, expect, type Page, test } from "@playwright/test";

// A signed-in reader in a real browser against an Acme-branded flare-server
// with memory stores, as crates/flare-server/tests/server/brand.rs starts
// it. That test shares one flare with the reader and passes the server's
// origin, the reader's session cookie and the flare's id. The reader sees
// the brand's name, logo and site links (in a Links menu on a phone), opens
// the appearance menu under their initials, and chooses Dark, Light and
// System in turn. In each theme the page passes axe, colour contrast with
// the brand's accent included.
function setting(name: string): string {
  const value = process.env[name];
  if (value === undefined || value === "") throw new Error(`${name} is not set`);
  return value;
}

const origin = setting("FLARE_JOURNEY_ORIGIN");
const readerCookie = setting("FLARE_JOURNEY_COOKIE");
const flare = setting("FLARE_JOURNEY_FLARE");
const path = `/s/${flare}`;

async function axe(page: Page): Promise<string[]> {
  const report = await new AxeBuilder({ page }).analyze();
  return report.violations.flatMap((violation) =>
    violation.nodes.map(
      (node) => `${violation.id}: ${node.target.join(" ")}: ${node.failureSummary ?? ""}`,
    ),
  );
}

/**
 * Sends the session cookie, and the appearance cookie when given, on every
 * request. Chromium refuses a `__Host-` cookie set through the DevTools
 * protocol for an http origin, so the cookies travel as a header. Chromium
 * does keep the appearance cookie the server sets, and then sends its jar
 * in place of this header, so `choose` checks the jar and empties it.
 */
async function cookies(context: BrowserContext, appearance?: string) {
  const header = appearance ? `${readerCookie}; ${appearance}` : readerCookie;
  await context.setExtraHTTPHeaders({ Cookie: header });
}

/**
 * Whether a choice is being followed. The browser follows the 303 with the
 * appearance cookie from its jar and without the session header, so that
 * one page load answers 401; the journey ignores errors logged meanwhile.
 */
let following = false;

/** The page's background colour, which the theme's tokens set. */
async function background(page: Page): Promise<string> {
  return page.evaluate(() => getComputedStyle(document.body).backgroundColor);
}

/**
 * Chooses `name` from the appearance menu and returns the cookie the
 * server set, after the browser follows the 303 back to the page. The
 * browser keeps `kept` as the appearance cookie's value, or none for
 * System; the jar is then emptied for the next request.
 */
async function choose(page: Page, name: string, kept?: string): Promise<string> {
  await page.locator("summary.who").click();
  const menu = page.locator("details.appearance .menu");
  await expect(menu).toBeVisible();
  await expect(menu.getByText("Signed in as")).toBeVisible();
  const posted = page.waitForResponse(
    (response) =>
      response.url() === `${origin}/flare/appearance` && response.request().method() === "POST",
  );
  following = true;
  await menu.getByRole("button", { name }).click();
  const reply = await posted;
  expect(reply.status()).toBe(303);
  await page.waitForURL(`${origin}${path}`);
  const jar = await page.context().cookies(origin);
  const appearance = jar.find((cookie) => cookie.name === "__Host-flare_appearance");
  expect(appearance?.value).toBe(kept);
  if (appearance) {
    expect(appearance.httpOnly).toBe(true);
    expect(appearance.sameSite).toBe("Lax");
  }
  await page.context().clearCookies();
  following = false;
  return (await reply.headerValue("set-cookie")) ?? "";
}

test("a reader sees the brand and chooses dark, light and system appearance", async ({
  page,
  context,
}, info) => {
  await cookies(context);
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error" && !following) errors.push(message.text());
  });

  await page.goto(`${origin}${path}`);
  await expect(page).toHaveTitle("Release notes for 0.9 - Acme Research");
  const brand = page.locator("header .brand");
  await expect(brand).toContainText("Acme Research");
  const logo = brand.locator("img.logo:visible");
  await expect(logo).toHaveCount(1);
  expect(await logo.evaluate((image: HTMLImageElement) => image.naturalWidth > 0)).toBe(true);
  expect((await logo.boundingBox())?.height).toBe(24);

  const phone = info.project.name === "phone";
  const links = page.getByRole("navigation", { name: "Site links" });
  if (phone) {
    await expect(links).toBeHidden();
    await page.getByText("Links", { exact: true }).click();
    const menu = page.locator("details.links-menu .menu");
    await expect(menu.getByRole("link", { name: "Handbook" })).toBeVisible();
    await expect(menu.getByRole("link", { name: /Status/ })).toHaveAttribute("target", "_blank");
  } else {
    await expect(links.getByRole("link")).toHaveCount(3);
    await expect(
      links.getByRole("link", { name: /^Status\s*, opens in a new tab$/ }),
    ).toHaveAttribute("rel", "noopener noreferrer");
    await expect(page.locator("details.links-menu")).toBeHidden();
  }
  expect(await axe(page)).toEqual([]);
  const system = await background(page);
  await page.screenshot({ path: info.outputPath(`brand-system-${info.project.name}.png`) });

  await page.locator("summary.who").click();
  await expect(page.getByRole("button", { name: "System" })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  expect(await axe(page)).toEqual([]);
  await page.screenshot({ path: info.outputPath(`brand-menu-${info.project.name}.png`) });
  await page.locator("summary.who").click();

  const dark = await choose(page, "Dark", "dark");
  expect(dark).toContain("__Host-flare_appearance=dark");
  expect(dark).toContain("Max-Age=31536000");
  await cookies(context, "__Host-flare_appearance=dark");
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  const darkBackground = await background(page);
  await page.locator("summary.who").click();
  await expect(page.getByRole("button", { name: /Dark/ })).toHaveAttribute("aria-pressed", "true");
  expect(await axe(page)).toEqual([]);
  await page.screenshot({ path: info.outputPath(`brand-dark-${info.project.name}.png`) });
  await page.locator("summary.who").click();

  const light = await choose(page, "Light", "light");
  expect(light).toContain("__Host-flare_appearance=light");
  await cookies(context, "__Host-flare_appearance=light");
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  const lightBackground = await background(page);
  expect(lightBackground).not.toBe(darkBackground);
  expect(await axe(page)).toEqual([]);
  await page.screenshot({ path: info.outputPath(`brand-light-${info.project.name}.png`) });

  const cleared = await choose(page, "System");
  expect(cleared).toContain("__Host-flare_appearance=;");
  expect(cleared).toContain("Max-Age=0");
  await cookies(context);
  await page.reload();
  await expect(page.locator("html")).not.toHaveAttribute("data-theme", /.*/);
  expect(await background(page)).toBe(system);
  const expected = info.project.name === "dark" ? darkBackground : lightBackground;
  expect(system).toBe(expected);
  expect(errors).toEqual([]);
});
