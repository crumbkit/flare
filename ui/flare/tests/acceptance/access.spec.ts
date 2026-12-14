import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";

// A signed-in person without access, and then the flare's owner, in a real
// browser against flare-server with memory stores and hosted.no_access set
// to ask_owner, as crates/flare-server/tests/server/access.rs starts it.
// That test shares one flare for each project, titled "Quarterly plan",
// and passes the server's origin, the flares by project name, and the
// session cookies of carol, who has no access, and of alice, who owns
// them. carol opens the flare, sees the no-access page with no title,
// presses "Ask the owner for access" and sees the date her request was
// sent with no button. alice opens the same flare and sees carol's
// address on the "Asked for access" line. No page loads a script except
// the owner's reading page.
function setting(name: string): string {
  const value = process.env[name];
  if (value === undefined || value === "") throw new Error(`${name} is not set`);
  return value;
}

const origin = setting("FLARE_JOURNEY_ORIGIN");
const requesterCookie = setting("FLARE_JOURNEY_COOKIE");
const ownerCookie = setting("FLARE_JOURNEY_OWNER_COOKIE");
const flares: Record<string, string> = JSON.parse(setting("FLARE_JOURNEY_FLARES"));

async function axe(page: Page): Promise<string[]> {
  const report = await new AxeBuilder({ page }).analyze();
  return report.violations.flatMap((violation) =>
    violation.nodes.map(
      (node) => `${violation.id}: ${node.target.join(" ")}: ${node.failureSummary ?? ""}`,
    ),
  );
}

test("a person without access asks the owner, sees when they asked, and the owner sees who asked", async ({
  page,
  context,
}, info) => {
  const id = flares[info.project.name];
  if (id === undefined) throw new Error(`no flare for the project ${info.project.name}`);
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  // Chromium logs a console error for every document that answers 4xx. The
  // no-access page answers 403 by design, and the redirect after the press
  // answers 401 because Chromium drops the hand-set cookie on it, so the
  // journey leaves out those two statuses and keeps every other error.
  const expected = /^Failed to load resource: the server responded with a status of 40[13] /;
  page.on("console", (message) => {
    if (message.type() === "error" && !expected.test(message.text())) errors.push(message.text());
  });

  // Chromium refuses a `__Host-` cookie set through the DevTools protocol
  // for an http origin, so every request carries the session cookie as a
  // header instead.
  await context.setExtraHTTPHeaders({ Cookie: requesterCookie });
  const response = await page.goto(`${origin}/s/${id}`);
  expect(response?.status()).toBe(403);
  await expect(
    page.getByRole("heading", { level: 1, name: "You cannot open this flare" }),
  ).toBeVisible();
  await expect(
    page.getByText("A flare is at this link, but it is not shared with you."),
  ).toBeVisible();
  await expect(page.getByText("Quarterly plan")).toHaveCount(0);
  await expect(page.getByText("alice@example.com")).toHaveCount(0);
  expect(await axe(page)).toEqual([]);
  expect(await page.locator("script").count()).toBe(0);
  await page.screenshot({
    path: info.outputPath(`access-ask-${info.project.name}.png`),
    fullPage: true,
  });

  // The press answers 303 back to the flare. Chromium drops a Cookie
  // header set by hand when it follows a redirect, so the journey checks the
  // 303 and then opens the flare again, as the redirect would.
  const [pressed] = await Promise.all([
    page.waitForResponse(
      (reply) => reply.request().method() === "POST" && reply.url() === `${origin}/s/${id}/access`,
    ),
    page.getByRole("button", { name: "Ask the owner for access" }).click(),
  ]);
  expect(pressed.status()).toBe(303);
  expect(await pressed.headerValue("location")).toBe(`/s/${id}`);
  await page.goto(`${origin}/s/${id}`);
  await expect(
    page.getByText(/^Your request for access was sent on \d{1,2} \w+ \d{4}\.$/),
  ).toBeVisible();
  await expect(page.getByRole("button", { name: "Ask the owner for access" })).toHaveCount(0);
  expect(await axe(page)).toEqual([]);
  await page.screenshot({
    path: info.outputPath(`access-sent-${info.project.name}.png`),
    fullPage: true,
  });

  await context.setExtraHTTPHeaders({ Cookie: ownerCookie });
  await page.goto(`${origin}/s/${id}`);
  await expect(page.getByRole("heading", { level: 1, name: "Quarterly plan" })).toBeVisible();
  const asked = page.locator(".share-meta .asked");
  await expect(asked).toContainText("Asked for access");
  await expect(asked).toContainText("carol@example.com");
  expect(await axe(page)).toEqual([]);
  expect(errors).toEqual([]);
  await page.screenshot({
    path: info.outputPath(`access-owner-${info.project.name}.png`),
    fullPage: true,
  });
});
