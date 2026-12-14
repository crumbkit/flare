import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";

// A signed-in owner in a real browser against flare-server with memory
// stores, as crates/flare-server/tests/server/mine.rs starts it. That test
// gives the owner 51 flares, titled "Flare 0" to "Flare 50" with "Flare 50"
// the newest, and passes the server's origin and the owner's session
// cookie. The owner opens Shared by me, sees 50 rows and the count, follows
// "Show the next 50", and sees the one oldest flare and no further link.
// The page's only script is the header menus' script, so the journey also
// checks that no other script runs.
function setting(name: string): string {
  const value = process.env[name];
  if (value === undefined || value === "") throw new Error(`${name} is not set`);
  return value;
}

const origin = setting("FLARE_JOURNEY_ORIGIN");
const ownerCookie = setting("FLARE_JOURNEY_COOKIE");

async function axe(page: Page): Promise<string[]> {
  const report = await new AxeBuilder({ page }).analyze();
  return report.violations.flatMap((violation) =>
    violation.nodes.map(
      (node) => `${violation.id}: ${node.target.join(" ")}: ${node.failureSummary ?? ""}`,
    ),
  );
}

test("an owner of 51 flares sees the first 50, follows Show the next 50 and sees the oldest one", async ({
  page,
  context,
}, info) => {
  // Chromium refuses a `__Host-` cookie set through the DevTools protocol
  // for an http origin, so every request carries the session cookie as a
  // header instead.
  await context.setExtraHTTPHeaders({ Cookie: ownerCookie });
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(message.text());
  });

  await page.goto(`${origin}/mine`);
  await expect(page.getByRole("heading", { level: 1, name: "Shared by me" })).toBeVisible();
  await expect(page.getByText("You have shared 51 flares.")).toBeVisible();
  const nav = page.getByRole("navigation", { name: "Flare" });
  await expect(nav.getByRole("link", { name: "Shared by me" })).toHaveAttribute(
    "aria-current",
    "page",
  );
  await expect(nav.getByRole("link", { name: "Inbox" })).toHaveAttribute("href", "/inbox");
  const list = page.getByRole("list", { name: "Flares you shared" });
  await expect(list.getByRole("listitem")).toHaveCount(50);
  await expect(list.getByRole("listitem").first()).toContainText("Flare 50");
  await expect(list.getByRole("listitem").first()).toContainText("first shared");
  expect(await axe(page)).toEqual([]);
  await page.screenshot({
    path: info.outputPath(`mine-first-${info.project.name}.png`),
    fullPage: true,
  });

  await page.getByRole("link", { name: "Show the next 50" }).click();
  await expect(page).toHaveURL(/\/mine\?after=/);
  await expect(list.getByRole("listitem")).toHaveCount(1);
  const oldest = list.getByRole("listitem").first();
  await expect(oldest.getByRole("link", { name: "Flare 0" })).toHaveAttribute(
    "href",
    /^\/s\/[0-9a-f]{32}$/,
  );
  await expect(oldest).toContainText("Markdown");
  await expect(oldest).toContainText("version 1");
  await expect(page.getByRole("link", { name: "Show the next 50" })).toHaveCount(0);
  expect(await axe(page)).toEqual([]);
  const scripts = page.locator("script");
  await expect(scripts).toHaveCount(1);
  await expect(scripts).toHaveAttribute("src", /^\/flare\/assets\/menus-[\w-]+\.js$/);
  expect(errors).toEqual([]);
  await page.screenshot({
    path: info.outputPath(`mine-last-${info.project.name}.png`),
    fullPage: true,
  });
});
