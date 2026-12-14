import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";

// A signed-in admin and a signed-in person who is not an admin, in a real
// browser against flare-server with memory stores, as
// crates/flare-server/tests/server/usage.rs starts it. That test turns the
// usage page on for one admin, has alice share 3 flares, and passes the
// server's origin, the admin's session cookie and the other person's. The
// admin sees the tiles, the chart and the table of 12 weeks; the other
// person sees the refusal and no counts. The page loads no script, so the
// journey also checks that none runs.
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
  // Chromium refuses a `__Host-` cookie set through the DevTools protocol
  // for an http origin, so every request carries the session cookie as a
  // header instead.
  await context.setExtraHTTPHeaders({ Cookie: adminCookie });
  const errors = watch(page);

  await page.goto(`${origin}/flare/usage`);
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
  for (const secret of ["alice", "Flare 0", "Flare 2"]) {
    await expect(page.getByText(secret)).toHaveCount(0);
  }
  expect(await axe(page)).toEqual([]);
  expect(await page.locator("script").count()).toBe(0);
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
  await context.setExtraHTTPHeaders({ Cookie: otherCookie });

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
