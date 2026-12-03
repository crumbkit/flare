import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";

// A signed-in reader opens a shared page that two shares respond to and
// sees both, newest first, between the article and the comments, in a real
// browser against flare-server with memory stores, as
// crates/flare-server/tests/server/responses.rs starts it. That test gives
// the server's origin, the reader's session cookie, the share's id and the
// two responses' titles, oldest first.
function setting(name: string): string {
  const value = process.env[name];
  if (value === undefined || value === "") throw new Error(`${name} is not set`);
  return value;
}

const origin = setting("FLARE_JOURNEY_ORIGIN");
const cookie = setting("FLARE_JOURNEY_COOKIE");
const share = setting("FLARE_JOURNEY_SHARE");
const [older, newer] = setting("FLARE_JOURNEY_RESPONSES").split("\n");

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

test("a reader sees the two shares that respond to a page, newest first, above its comments", async ({
  page,
  context,
}, info) => {
  if (older === undefined || newer === undefined) throw new Error("two responses are named");
  // Chromium refuses a `__Host-` cookie set through the DevTools protocol
  // for an http origin, so every request carries the session cookie as a
  // header instead.
  await context.setExtraHTTPHeaders({ Cookie: cookie });
  const { violations, errors } = await watch(page);

  await page.goto(`${origin}/s/${share}`);
  await expect(page.getByRole("link", { name: "2 responses" })).toHaveAttribute(
    "href",
    "#responses",
  );
  const section = page.getByRole("region", { name: "Responses" });
  const list = section.getByRole("list", { name: "Responses" });
  await expect(list.getByRole("listitem")).toHaveCount(2);
  await expect(section.getByText("2 shares respond to this page")).toBeVisible();
  const titles = await list.locator(".item-title").allTextContents();
  expect(titles).toEqual([newer, older]);
  await expect(list.getByRole("listitem").first()).toContainText("responds to version 1");
  await expect(section.getByText(`flare share <file> --re ${share}`)).toBeVisible();

  // As artboard 04 draws them, titles carry no underline until hovered and
  // the format chip has the page chips' padding and text colour.
  const title = list.locator(".item-title").first();
  await expect(title).toHaveCSS("text-decoration-line", "none");
  await title.hover();
  await expect(title).toHaveCSS("text-decoration-line", "underline");
  const chip = list.locator(".chip").first();
  await expect(chip).toHaveCSS("padding", "2px 8px");
  const ink = await page.evaluate(() => getComputedStyle(document.body).color);
  await expect(chip).toHaveCSS("color", ink);

  // The section sits between the article and the comments.
  const order = await page.evaluate(() => {
    const article = document.querySelector("main article.doc");
    const responses = document.querySelector("section#responses");
    const comments = document.querySelector("section#comments");
    if (!article || !responses || !comments) return false;
    const follows = (a: Node, b: Node) =>
      (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
    return follows(article, responses) && follows(responses, comments);
  });
  expect(order).toBe(true);

  await list.getByRole("link", { name: newer }).click();
  // The response's page shows its title, and its Markdown starts with it too.
  await expect(page.getByRole("heading", { level: 1, name: newer }).first()).toBeVisible();
  await page.goBack();
  await expect(list.getByRole("listitem")).toHaveCount(2);

  expect(await axe(page)).toEqual([]);
  expect(violations).toEqual([]);
  expect(errors).toEqual([]);
  await page.screenshot({
    path: info.outputPath(`responses-${info.project.name}.png`),
    fullPage: true,
  });
});
