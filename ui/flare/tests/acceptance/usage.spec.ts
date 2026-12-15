import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";
import { signIn } from "./session.ts";

// A signed-in admin and a signed-in person who is not an admin, in a real
// browser against flare-server with memory stores, as
// crates/flare-server/tests/server/usage.rs starts it. That test turns the
// usage page on for one admin, has alice share 3 flares, and passes the
// server's origin, the admin's session cookie and the other person's. The
// admin sees the header, the tiles, the chart and the table of 12 weeks;
// the other person sees the refusal and no counts. The server reaches the
// browser through a TLS front, so the session cookie goes in the
// browser's jar. The admin also picks Dark from the appearance menu under
// their initials and returns to the usage page, and closes that menu with
// Escape. The page's only script is the header menus' script.
function setting(name: string): string {
  const value = process.env[name];
  if (value === undefined || value === "") throw new Error(`${name} is not set`);
  return value;
}

const origin = setting("FLARE_JOURNEY_ORIGIN");
const adminCookie = setting("FLARE_JOURNEY_COOKIE");
const otherCookie = setting("FLARE_JOURNEY_OTHER_COOKIE");

async function axe(page: Page, skip: string[] = []): Promise<string[]> {
  const report = await new AxeBuilder({ page }).disableRules(skip).analyze();
  return report.violations.flatMap((violation) =>
    violation.nodes.map(
      (node) => `${violation.id}: ${node.target.join(" ")}: ${node.failureSummary ?? ""}`,
    ),
  );
}

// The chart's two line-end labels must read as the mockup writes them, in
// sentence case with normal letter spacing, and each must sit wholly inside
// the chart, so no part of its value is cut off.
async function checkLabels(page: Page, where: string): Promise<void> {
  const chart = page.locator("svg.chart");
  const labels = chart.locator("text").filter({ hasText: /shared, \d/i });
  await expect(labels).toHaveText(["Documents shared, 0", "People who shared, 0"]);
  const box = await chart.boundingBox();
  if (box === null) throw new Error(`${where}: the chart has no box`);
  for (const label of await labels.all()) {
    const style = await label.evaluate((node) => {
      const computed = getComputedStyle(node);
      return { transform: computed.textTransform, spacing: computed.letterSpacing };
    });
    expect(style, where).toEqual({ transform: "none", spacing: "normal" });
    const own = await label.boundingBox();
    if (own === null) throw new Error(`${where}: a label has no box`);
    expect(own.x, where).toBeGreaterThanOrEqual(box.x);
    expect(own.y, where).toBeGreaterThanOrEqual(box.y);
    expect(own.x + own.width, where).toBeLessThanOrEqual(box.x + box.width);
    expect(own.y + own.height, where).toBeLessThanOrEqual(box.y + box.height);
  }
}

/** Checks that `page` loads the header menus' script and no other script. */
async function expectOnlyMenus(page: Page) {
  const sources = await page
    .locator("script")
    .evaluateAll((scripts) => scripts.map((script) => script.getAttribute("src")));
  expect(sources).toEqual([expect.stringMatching(/^\/flare\/assets\/menus-[\w-]+\.js$/)]);
}

function watch(page: Page): string[] {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(message.text());
  });
  return errors;
}

test("an admin sees the counts, the weekly chart and its table of 12 weeks", async ({
  page,
  context,
}, info) => {
  await signIn(context, origin, adminCookie);
  const errors = watch(page);

  await page.goto(`${origin}/flare/usage`);
  await expect(page.locator("header.bar summary.who")).toBeVisible();
  await expect(page.getByRole("heading", { level: 1, name: "Usage" })).toBeVisible();
  await expect(page.getByText(/^Counted at \d\d:\d\d UTC on /)).toBeVisible();
  const nav = page.getByRole("navigation", { name: "Flare" });
  await expect(nav.getByRole("link", { name: "Inbox" })).toHaveAttribute("href", "/inbox");
  await expect(nav.getByRole("link", { name: "Shared by me" })).toHaveAttribute("href", "/mine");
  await expect(page.locator(".stat", { hasText: "Documents" }).first()).toContainText("3");
  await expect(
    page.locator(".stat", { hasText: "People who have shared a document" }),
  ).toContainText("1");
  await expect(
    page.getByRole("img", { name: /^Documents shared and people who shared, each week/ }),
  ).toBeVisible();
  const table = page.getByRole("table");
  await expect(table.getByRole("columnheader")).toHaveText([
    "Week of",
    "Documents shared",
    "People who shared",
  ]);
  await expect(table.locator("tbody tr")).toHaveCount(12);
  await checkLabels(page, info.project.name);
  // The chart at the mockup's desktop and phone widths, in light and dark.
  const size = page.viewportSize();
  for (const width of [1180, 390]) {
    for (const colorScheme of ["light", "dark"] as const) {
      await page.setViewportSize({ width, height: 900 });
      await page.emulateMedia({ colorScheme });
      await checkLabels(page, `${info.project.name} ${width} ${colorScheme}`);
      await page.locator("section.panel").screenshot({
        path: info.outputPath(`usage-chart-${width}-${colorScheme}-${info.project.name}.png`),
      });
    }
  }
  if (size !== null) await page.setViewportSize(size);
  await page.emulateMedia({ colorScheme: info.project.use.colorScheme ?? null });
  for (const secret of ["alice", "Flare 0", "Flare 2"]) {
    await expect(page.getByText(secret)).toHaveCount(0);
  }
  expect(await axe(page)).toEqual([]);
  await expectOnlyMenus(page);
  expect(errors).toEqual([]);
  await page.screenshot({
    path: info.outputPath(`usage-admin-${info.project.name}.png`),
    fullPage: true,
  });
});

test("a signed-in person who is not an admin sees the refusal and no counts", async ({
  page,
  context,
}, info) => {
  await signIn(context, origin, otherCookie);

  const response = await page.goto(`${origin}/flare/usage`);
  expect(response?.status()).toBe(403);
  await expect(page.getByText("Only this site's admins can see the usage page.")).toBeVisible();
  await expect(page.getByRole("heading", { level: 1, name: "Usage" })).toHaveCount(0);
  await expect(page.getByRole("table")).toHaveCount(0);
  // A deliberate shortcut: the refusal is the server's shared problem page,
  // which every refusal on the site uses. It has no h1 and its band sits
  // outside a landmark, before this change as after it, so this check
  // leaves out those two rules and holds the page to every other one.
  expect(await axe(page, ["page-has-heading-one", "region"])).toEqual([]);
  // The browser logs the 403 itself as a console error, so this test checks
  // for script on the page in place of the error log.
  expect(await page.locator("script").count()).toBe(0);
  await page.screenshot({
    path: info.outputPath(`usage-refused-${info.project.name}.png`),
    fullPage: true,
  });
});

test("an admin picks Dark from the appearance menu and returns to the usage page in dark", async ({
  page,
  context,
}) => {
  await signIn(context, origin, adminCookie);
  const errors = watch(page);
  await page.goto(`${origin}/flare/usage`);
  await page.locator("summary.who").click();
  const menu = page.locator("details.appearance .menu");
  await expect(menu).toBeVisible();
  const posted = page.waitForResponse(
    (response) =>
      response.url() === `${origin}/flare/appearance` && response.request().method() === "POST",
  );
  const loaded = page.waitForEvent("load");
  await menu.getByRole("button", { name: "Dark" }).click();
  expect((await posted).status()).toBe(303);
  await loaded;
  await page.waitForURL(`${origin}/flare/usage`);
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await expect(page.getByRole("heading", { level: 1, name: "Usage" })).toBeVisible();
  await page.locator("summary.who").click();
  await expect(page.getByRole("button", { name: /Dark/ })).toHaveAttribute("aria-pressed", "true");
  expect(await axe(page)).toEqual([]);
  expect(errors).toEqual([]);
});

test("Escape closes the appearance menu on the usage page and returns focus to the initials", async ({
  page,
  context,
}) => {
  await signIn(context, origin, adminCookie);
  await page.goto(`${origin}/flare/usage`);
  const details = page.locator("details.appearance");
  const trigger = details.locator("summary");
  const open = () => details.evaluate((element: HTMLDetailsElement) => element.open);
  await trigger.focus();
  await page.keyboard.press("Enter");
  expect(await open()).toBe(true);
  await page.keyboard.press("Escape");
  expect(await open()).toBe(false);
  await expect(trigger).toBeFocused();
});
