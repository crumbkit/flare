import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";
import { signIn } from "./session.ts";

// A signed-in person without access, and then the flare's owner, in a real
// browser against flare-server with memory stores and hosted.no_access set
// to ask_owner, as crates/flare-server/tests/server/access.rs starts it
// behind a TLS front. It runs in Chromium and in WebKit.
// That test shares one flare for each project, titled "Quarterly plan",
// and passes the server's origin, the flares by project name, and the
// session cookies of carol, who has no access, and of alice, who owns
// them. carol opens the flare, sees the no-access page with no title,
// presses "Ask the owner for access" and sees the date her request was
// sent with no button. alice opens the same flare and sees carol's
// address on the "Asked for access" line. The no-access page loads the
// header menus' script and no other.
function setting(name: string): string {
  const value = process.env[name];
  if (value === undefined || value === "") throw new Error(`${name} is not set`);
  return value;
}

const origin = setting("FLARE_JOURNEY_ORIGIN");
const requesterCookie = setting("FLARE_JOURNEY_COOKIE");
const ownerCookie = setting("FLARE_JOURNEY_OWNER_COOKIE");
const flares: Record<string, string> = JSON.parse(setting("FLARE_JOURNEY_FLARES"));

/** Checks that `page` loads the header menus' script and no other script. */
async function expectOnlyMenus(page: Page) {
  const sources = await page
    .locator("script")
    .evaluateAll((scripts) => scripts.map((script) => script.getAttribute("src")));
  expect(sources).toEqual([expect.stringMatching(/^\/flare\/assets\/menus-[\w-]+\.js$/)]);
}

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
  // A browser logs a console error for a document that answers 4xx. The
  // no-access page answers 403 by design, so the journey leaves out that
  // status and keeps every other error.
  const expected = /^Failed to load resource: the server responded with a status of 403/;
  page.on("console", (message) => {
    if (message.type() === "error" && !expected.test(message.text())) errors.push(message.text());
  });

  await signIn(context, origin, requesterCookie);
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
  await expectOnlyMenus(page);
  await page.screenshot({
    path: info.outputPath(`access-ask-${info.project.name}.png`),
    fullPage: true,
  });

  // The press answers 303 back to the flare, which the browser follows
  // with the session cookie from its jar.
  const [pressed] = await Promise.all([
    page.waitForResponse(
      (reply) => reply.request().method() === "POST" && reply.url() === `${origin}/s/${id}/access`,
    ),
    page.getByRole("button", { name: "Ask the owner for access" }).click(),
  ]);
  expect(pressed.status()).toBe(303);
  expect(await pressed.headerValue("location")).toBe(`/s/${id}`);
  await page.waitForURL(`${origin}/s/${id}`);
  await expect(
    page.getByText(/^Your request for access was sent on \d{1,2} \w+ \d{4}\.$/),
  ).toBeVisible();
  await expect(page.getByRole("button", { name: "Ask the owner for access" })).toHaveCount(0);
  expect(await axe(page)).toEqual([]);
  await expectOnlyMenus(page);
  await page.screenshot({
    path: info.outputPath(`access-sent-${info.project.name}.png`),
    fullPage: true,
  });

  await signIn(context, origin, ownerCookie);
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
