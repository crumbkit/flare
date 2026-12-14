import AxeBuilder from "@axe-core/playwright";
import { type Browser, expect, type Page, test } from "@playwright/test";

// Two signed-in people in a real browser against flare-server with memory
// stores, as crates/flare-server/tests/server/inbox.rs starts it. That test
// shares one flare from the sharer to the reader for each project (light,
// dark, phone and webkit), so the projects never read each other's markers, and
// gives the server's origin, both session cookies, the flares' ids by
// project and the title they share. The reader sees the flare as a new
// share, opens it, sees the row clear, and sees "1 new comment" after the
// sharer comments.
function setting(name: string): string {
  const value = process.env[name];
  if (value === undefined || value === "") throw new Error(`${name} is not set`);
  return value;
}

const origin = setting("FLARE_JOURNEY_ORIGIN");
const readerCookie = setting("FLARE_JOURNEY_COOKIE");
const sharerCookie = setting("FLARE_JOURNEY_SHARER_COOKIE");
/** The flare of each project, from pairs such as `light:<id>`. */
const shares = new Map<string, string>();
for (const pair of setting("FLARE_JOURNEY_SHARES").split(",")) {
  const [project, id] = pair.split(":");
  if (project !== undefined && id !== undefined) shares.set(project, id);
}
const baseTitle = setting("FLARE_JOURNEY_TITLE");

/** Collects Content-Security-Policy violations and logged errors. */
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
    if (message.type() === "error") errors.push(message.text());
  });
  return { violations, errors };
}

async function axe(page: Page): Promise<string[]> {
  const report = await new AxeBuilder({ page }).analyze();
  return report.violations.flatMap((violation) =>
    violation.nodes.map(
      (node) => `${violation.id}: ${node.target.join(" ")}: ${node.failureSummary ?? ""}`,
    ),
  );
}

/** The sharer comments on `share` from its reading page, in their own browser context. */
async function comment(browser: Browser, share: string, text: string) {
  // Chromium refuses a `__Host-` cookie set through the DevTools protocol
  // for an http origin, so every request carries the session cookie as a
  // header instead.
  const context = await browser.newContext({ extraHTTPHeaders: { Cookie: sharerCookie } });
  const page = await context.newPage();
  await page.goto(`${origin}/s/${share}`);
  const section = page.getByRole("region", { name: "Comments" });
  await section.getByRole("textbox", { name: "Comment on the whole page" }).fill(text);
  await section.getByRole("button", { name: "Comment" }).click();
  await expect(section.getByRole("status").filter({ hasText: "Comment sent" })).toHaveCount(1);
  await context.close();
}

test("a reader sees a new share, opens it, sees it cleared and then sees one new comment", async ({
  page,
  context,
  browser,
}, info) => {
  const share = shares.get(info.project.name);
  if (share === undefined) throw new Error(`no flare for ${info.project.name}`);
  const title = `${baseTitle} (${info.project.name})`;
  await context.setExtraHTTPHeaders({ Cookie: readerCookie });
  const { violations, errors } = await watch(page);

  await page.goto(`${origin}/inbox`);
  const list = page.getByRole("list", { name: "Flares shared with you" });
  const row = list.getByRole("listitem").filter({ hasText: title });
  await expect(row.getByText("new share")).toBeVisible();
  await expect(row.getByRole("img", { name: "New" })).toBeVisible();
  await expect(row).toContainText("shared with you");
  // The link's accessible name holds its count, as artboard 05 writes it.
  const inbox = page
    .getByRole("navigation", { name: "Flare" })
    .getByRole("link", { name: /^Inbox \d+ new$/ });
  await expect(inbox).toHaveAttribute("aria-current", "page");
  await expect(page.getByText(/flares? (is|are) shared with you\./)).toBeVisible();
  expect(await axe(page)).toEqual([]);

  const stored = page.waitForResponse(
    (response) =>
      response.url().endsWith(`/api/seen/${share}`) && response.request().method() === "PUT",
  );
  await row.getByRole("link", { name: title }).click();
  await expect(page.getByRole("heading", { level: 1, name: title }).first()).toBeVisible();
  expect((await stored).status()).toBe(200);
  await expect(
    page.getByRole("navigation", { name: "Flare" }).getByRole("link", { name: "Inbox" }),
  ).toHaveAttribute("href", "/inbox");

  await page.goto(`${origin}/inbox`);
  await expect(row.getByText("No comments")).toBeVisible();
  await expect(row.getByText("new share")).toHaveCount(0);
  await expect(row.getByRole("img", { name: "New" })).toHaveCount(0);

  await comment(browser, share, `Does the margin apply to the Curlew too? (${info.project.name})`);
  await page.reload();
  await expect(row.getByText("1 new comment")).toBeVisible();
  await page.getByRole("button", { name: /^New \d+$/ }).click();
  await expect(row).toBeVisible();
  await page.getByRole("button", { name: /^All \d+$/ }).click();

  expect(await axe(page)).toEqual([]);
  expect(violations).toEqual([]);
  expect(errors).toEqual([]);
  await page.screenshot({
    path: info.outputPath(`inbox-${info.project.name}.png`),
    fullPage: true,
  });
});
