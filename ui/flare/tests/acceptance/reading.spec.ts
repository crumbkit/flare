import { readFile } from "node:fs/promises";
import { join } from "node:path";
import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";

const ORIGIN = "http://flare.test";
const PAGE = `${ORIGIN}/s/sample`;
const sample = process.env.FLARE_READING_SAMPLE ?? join(import.meta.dirname, "../../sample");
const assets = join(import.meta.dirname, "../../dist/assets");
const fonts = join(import.meta.dirname, "../../../../crates/flare-server/fonts");

/**
 * Serves the sample page, the stylesheet, the built files and the fonts that
 * flare-server vendors from one origin, answers the comments section's
 * read with an empty thread, and takes the seen entry's marker write. The comments journey, comments.spec.ts, runs
 * against a real server.
 */
async function serve(page: Page): Promise<void> {
  const policy = (await readFile(join(sample, "policy.txt"), "utf8")).trim();
  await page.route(`${ORIGIN}/**`, async (route) => {
    const path = new URL(route.request().url()).pathname;
    if (path === "/s/sample") {
      await route.fulfill({
        contentType: "text/html; charset=utf-8",
        headers: { "Content-Security-Policy": policy },
        body: await readFile(join(sample, "page.html"), "utf8"),
      });
    } else if (path === "/api/comments") {
      await route.fulfill({ json: { flare: "sample", comments: [] } });
    } else if (path.startsWith("/api/seen/") && route.request().method() === "PUT") {
      await route.fulfill({ json: route.request().postDataJSON() });
    } else if (path === "/flare/style.css") {
      await route.fulfill({
        contentType: "text/css; charset=utf-8",
        body: await readFile(join(sample, "style.css"), "utf8"),
      });
    } else if (
      path.startsWith("/flare/assets/") &&
      path.endsWith(".woff2") &&
      !path.includes("..")
    ) {
      await route.fulfill({
        contentType: "font/woff2",
        body: await readFile(join(fonts, path.slice("/flare/assets/".length))),
      });
    } else if (path.startsWith("/flare/assets/") && !path.includes("..")) {
      await route.fulfill({
        contentType: "text/javascript; charset=utf-8",
        body: await readFile(join(assets, path.slice("/flare/assets/".length))),
      });
    } else {
      await route.fulfill({ status: 404, body: "" });
    }
  });
}

test("a reader opens artboard 01's sample share with its diagram, caption and coloured code", async ({
  page,
}, info) => {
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
    if (message.type() === "error") {
      errors.push(message.text());
    }
  });
  await serve(page);

  await page.goto(PAGE);
  await expect(page.locator("body")).toHaveAttribute("data-reading", "done", { timeout: 30_000 });

  await expect(page.getByRole("heading", { level: 1 })).toHaveText(
    "Weather holds for the island ferry",
  );
  await expect(page.locator(".share-meta")).toContainText("Shared by alice@example.com with you");
  await expect(page.locator(".bar")).toHaveText(/flare.*BO/s);
  const comments = page.getByRole("region", { name: "Comments" });
  await expect(comments.getByText("None yet")).toBeVisible();
  await expect(page.getByRole("link", { name: "No comments" })).toHaveAttribute(
    "href",
    "#comments",
  );
  const figure = page.locator("figure.diagram");
  await expect(figure).toHaveAttribute("data-diagram", "drawn");
  await expect(figure.locator("figcaption")).toHaveText(
    "Figure 1. What happens to one sailing when a forecast arrives.",
  );
  const drawing = figure.locator(".dg svg");
  await expect(drawing).toHaveCount(1);
  await expect(drawing).toBeVisible();
  // The box is named by the source's accDescr, the mockup's description of
  // the branches, so a screen reader does not hear the caption twice.
  await expect(figure.getByRole("img")).toHaveAccessibleName(
    "Flowchart. If the forecast gust is not over the limit, the sailing stays on. If it is, the sailing is held for the duty master's review. If the duty master confirms within 40 minutes, the sailing is cancelled and passengers are rebooked. If not, the sailing stays on.",
  );
  // Figure 1 draws the mockup's five nodes, and its 12 px edge labels show
  // at 10.5 px or more once the drawing is scaled into the column. On a
  // phone the drawing keeps that size and scrolls in its box.
  await expect(drawing.locator("g.limu-node")).toHaveText([
    "Forecast gustover the limit?",
    "Sailing stays on",
    "Hold the sailing",
    "Confirmed in40 minutes?",
    "Cancel and rebook",
  ]);
  const label = await drawing.evaluate((svg) => {
    const width = svg instanceof SVGSVGElement ? svg.viewBox.baseVal.width : 0;
    return (12 * svg.getBoundingClientRect().width) / width;
  });
  expect(label).toBeGreaterThanOrEqual(10.5);
  // The subgraph's border takes the line colour, as the mockup shows.
  await expect(drawing.locator("g.limu-flowchart-cluster > rect")).toHaveCSS(
    "stroke",
    await colour(page, "var(--line)"),
  );
  await expect(page.locator(".code pre.shiki")).toHaveCount(1);
  await expect(page.locator(".code button[data-copy]")).toBeVisible();
  // The code text is .92em of the block's 13 px, as the mockup draws it.
  await expect(page.locator(".code pre.shiki > code")).toHaveCSS("font-size", "11.96px");

  const table = page.locator(".doc > .scroll").first();
  if (info.project.name === "phone") {
    const widths = await table.evaluate((box) => ({
      scroll: box.scrollWidth,
      client: box.clientWidth,
      page: document.documentElement.scrollWidth,
      viewport: window.innerWidth,
    }));
    expect(widths.scroll).toBeGreaterThan(widths.client);
    expect(widths.page).toBeLessThanOrEqual(widths.viewport);
  }

  const axe = await new AxeBuilder({ page }).analyze();
  expect(
    axe.violations.flatMap((violation) =>
      violation.nodes.map(
        (node) => `${violation.id}: ${node.target.join(" ")}: ${node.failureSummary ?? ""}`,
      ),
    ),
  ).toEqual([]);
  expect(violations).toEqual([]);
  expect(errors).toEqual([]);
  await page.screenshot({
    path: info.outputPath(`reading-${info.project.name}.png`),
    fullPage: true,
  });
});

test.describe("with scripts turned off", () => {
  test.use({ javaScriptEnabled: false });

  test("a reader sees Figure 1 drawn, because the server drew it", async ({ page }) => {
    await serve(page);
    await page.goto(PAGE);
    const figure = page.locator("figure.diagram");
    await expect(figure).toHaveAttribute("data-diagram", "drawn");
    const drawing = figure.locator(".dg svg");
    await expect(drawing).toBeVisible();
    await expect(drawing.locator("g.limu-node")).toHaveCount(5);
    await expect(page.locator("body")).not.toHaveAttribute("data-reading", "done");
  });
});

/** The computed colour that `value`, such as `var(--accent)`, gives. */
async function colour(page: Page, value: string): Promise<string> {
  return page.evaluate((css) => {
    const probe = document.createElement("span");
    probe.style.color = css;
    document.body.append(probe);
    const computed = getComputedStyle(probe).color;
    probe.remove();
    return computed;
  }, value);
}

test("a reader who has never shared sees the Get Flare link at the foot, below the article", async ({
  page,
  browserName,
}, info) => {
  await serve(page);
  await page.goto(PAGE);
  await expect(page.locator("body")).toHaveAttribute("data-reading", "done", { timeout: 30_000 });

  const foot = page.locator("footer.share-foot");
  await expect(foot.locator(".note")).toHaveText("Shared with Flare");
  const link = page.getByRole("link", { name: "Get Flare, opens in a new tab" });
  await expect(link).toHaveAttribute("target", "_blank");
  await expect(link).toHaveAttribute("rel", "noopener noreferrer");
  await expect(link).toContainText("Get Flare");

  const article = await page.locator("article.doc").boundingBox();
  const box = await foot.boundingBox();
  expect(article).not.toBeNull();
  expect(box).not.toBeNull();
  if (article && box) {
    expect(box.y).toBeGreaterThanOrEqual(article.y + article.height);
  }

  const accent = await colour(page, "var(--accent)");
  await link.hover();
  await expect(link).toHaveCSS("border-top-color", accent);
  await expect(link).toHaveCSS("background-color", await colour(page, "var(--accent-tint)"));
  await page.mouse.move(0, 0);
  await link.focus();
  // WebKit, like Safari, moves Tab focus between form controls only; Option
  // with Tab reaches links.
  const tab = browserName === "webkit" ? "Alt+Tab" : "Tab";
  await page.keyboard.press(`Shift+${tab}`);
  await page.keyboard.press(tab);
  await expect(link).toBeFocused();
  await expect(link).toHaveCSS("outline-width", "2px");
  await expect(link).toHaveCSS("outline-color", accent);

  const note = await foot.locator(".note").boundingBox();
  const linkBox = await link.boundingBox();
  expect(note).not.toBeNull();
  expect(linkBox).not.toBeNull();
  if (info.project.name === "phone" && note && linkBox) {
    expect(linkBox.y).toBeGreaterThanOrEqual(note.y + note.height);
    expect(linkBox.height).toBeGreaterThanOrEqual(44);
  } else if (note && linkBox) {
    expect(Math.abs(linkBox.y + linkBox.height / 2 - (note.y + note.height / 2))).toBeLessThan(2);
  }
  await foot.screenshot({ path: info.outputPath(`foot-${info.project.name}.png`) });
});
