import AxeBuilder from "@axe-core/playwright";
import { expect, type Locator, type Page, test } from "@playwright/test";
import { selectInArticle } from "./select.ts";
import { signIn } from "./session.ts";
import { openAndSettle } from "./settle.ts";

// A signed-in reader in a real browser against flare-server with memory
// stores, as crates/flare-server/tests/server/compare.rs starts it. That
// test has alice share four versions of "Release notes for 0.9" with the
// reader, and passes the server's origin, the reader's session cookie and
// the flare's id. The reader opens version 1, sees the banner, opens the
// version picker, follows "Compare with the latest", sees removed and
// added words, and picks another pair with the compare form. The compare
// page loads the header menus' script and no other, which the journey
// checks.
function setting(name: string): string {
  const value = process.env[name];
  if (value === undefined || value === "") throw new Error(`${name} is not set`);
  return value;
}

const origin = setting("FLARE_JOURNEY_ORIGIN");
const readerCookie = setting("FLARE_JOURNEY_COOKIE");
const flare = setting("FLARE_JOURNEY_FLARE");
const long = setting("FLARE_JOURNEY_LONG");

// The version list starts at its own left edge, and each entry, its tag
// included, stays on one line.
async function expectFlatRows(versions: Locator): Promise<void> {
  await expect(versions).toHaveCSS("padding-left", "0px");
  const rows = await versions.evaluate((list) => {
    const edge = list.getBoundingClientRect().left;
    return [...list.querySelectorAll("a")].map((link) => {
      const box = link.getBoundingClientRect();
      return { indent: box.left - edge, height: box.height };
    });
  });
  for (const row of rows) {
    expect(row.indent).toBeLessThanOrEqual(1);
    expect(row.height).toBeLessThan(40);
  }
}

async function axe(page: Page): Promise<string[]> {
  const report = await new AxeBuilder({ page }).analyze();
  return report.violations.flatMap((violation) =>
    violation.nodes.map(
      (node) => `${violation.id}: ${node.target.join(" ")}: ${node.failureSummary ?? ""}`,
    ),
  );
}

test("a reader opens an older version, sees the banner and the picker, and compares it with the latest", async ({
  page,
  context,
}, info) => {
  await signIn(context, origin, readerCookie);
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));

  await openAndSettle(page, () => page.goto(`${origin}/s/${flare}?version=1`));
  const banner = page.getByRole("note");
  await expect(banner).toContainText("You are reading version 1. The latest is version 4.");
  await expect(banner.getByRole("link", { name: "Read the latest" })).toHaveAttribute(
    "href",
    `/s/${flare}`,
  );

  await page.locator(".picker summary").click();
  const versions = page.getByRole("list", { name: "Versions" });
  await expect(versions).toBeVisible();
  await expect(versions.getByRole("listitem")).toHaveCount(4);
  await expect(versions.getByRole("listitem").first()).toContainText("Version 4");
  await expect(versions.getByRole("listitem").first()).toContainText("latest");
  const shown = versions.locator("a[aria-current='page']");
  await expect(shown).toHaveCount(1);
  await expect(shown).toContainText("Version 1");
  await expectFlatRows(versions);
  expect(await axe(page)).toEqual([]);
  await page.screenshot({
    path: info.outputPath(`versions-picker-${info.project.name}.png`),
    fullPage: true,
  });

  await banner.getByRole("link", { name: "Compare with the latest" }).click();
  await expect(page).toHaveURL(new RegExp(`/s/${flare}/compare\\?from=1&to=4$`));
  await expect(
    page.getByRole("heading", { level: 1, name: "Changes from version 1 to version 4" }),
  ).toBeVisible();
  const source = page.getByRole("region", {
    name: "Markdown source of version 4, with changes marked",
  });
  await expect(source.locator("del").first()).toBeVisible();
  await expect(source.locator("ins").first()).toBeVisible();
  // Whitespace at either end of a run stays outside its mark, so no
  // tinted space shows where a mark ends at a line wrap.
  const marked = await source.locator("del, ins").allTextContents();
  expect(marked.filter((text) => /^\s|\s$/.test(text))).toEqual([]);
  await expect(page.locator(".counts")).toContainText("words added");
  expect(await axe(page)).toEqual([]);
  const sources = await page
    .locator("script")
    .evaluateAll((scripts) => scripts.map((script) => script.getAttribute("src")));
  expect(sources).toEqual([expect.stringMatching(/^\/flare\/assets\/menus-[\w-]+\.js$/)]);
  await page.screenshot({
    path: info.outputPath(`versions-compare-${info.project.name}.png`),
    fullPage: true,
  });

  await page.getByLabel("From version").selectOption("3");
  await page.getByRole("button", { name: "Compare" }).click();
  await expect(page).toHaveURL(new RegExp(`/s/${flare}/compare\\?from=3&to=4$`));
  await expect(
    page.getByRole("heading", { level: 1, name: "Changes from version 3 to version 4" }),
  ).toBeVisible();
  await expect(source.locator("del")).toContainText(["keeps", "768"]);
  // A replaced word has one plain space between its two marks, so the
  // marks do not touch and copied text reads as two words.
  const replaced = await source.evaluate((region) =>
    [...region.querySelectorAll("del")]
      .filter((mark) => mark.nextElementSibling?.tagName === "INS")
      .map((mark) => ({
        removed: mark.textContent,
        between: mark.nextSibling?.textContent,
        added: mark.nextElementSibling?.textContent,
      })),
  );
  expect(replaced).toEqual([
    { removed: "keeps", between: " ", added: "drops" },
    { removed: "768", between: " ", added: "1024" },
  ]);
  expect(await source.textContent()).toContain("keeps drops the old export format");
  await page.screenshot({
    path: info.outputPath(`versions-replaced-${info.project.name}.png`),
    fullPage: true,
  });
  await expect(page.getByRole("link", { name: "Release notes for 0.9" })).toHaveAttribute(
    "href",
    `/s/${flare}`,
  );
  expect(await axe(page)).toEqual([]);
  expect(errors).toEqual([]);
});

test("a reader picks from fifteen versions and compares the first with the latest", async ({
  page,
  context,
}, info) => {
  await signIn(context, origin, readerCookie);
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));

  await openAndSettle(page, () => page.goto(`${origin}/s/${long}`));
  await page.locator(".picker summary").click();
  const versions = page.getByRole("list", { name: "Versions" });
  await expect(versions.getByRole("listitem")).toHaveCount(15);
  await expect(versions.locator("a[aria-current='page']")).toContainText("latest · shown");
  await expectFlatRows(versions);
  const fit = await versions.evaluate((list) => {
    const bottom = list.getBoundingClientRect().bottom;
    const rows = [...list.querySelectorAll("li")];
    return {
      shown: rows.filter((row) => row.getBoundingClientRect().bottom <= bottom + 0.5).length,
      scrolls: list.scrollHeight > list.clientHeight,
    };
  });
  expect(fit.shown).toBeGreaterThanOrEqual(12);
  expect(fit.scrolls).toBe(true);
  expect(await axe(page)).toEqual([]);
  await page.screenshot({
    path: info.outputPath(`picker-15-versions-${info.project.name}.png`),
    fullPage: true,
  });

  await page.goto(`${origin}/s/${long}/compare?from=1&to=15`);
  const source = page.getByRole("region", {
    name: "Markdown source of version 15, with changes marked",
  });
  const head = await source.evaluate((region) => ({
    title: region.firstElementChild?.textContent ?? "",
    foldAfter: region.firstElementChild?.nextElementSibling?.matches("details.fold") ?? false,
  }));
  expect(head).toEqual({ title: "# Ferry timetable", foldAfter: true });
  await expect(source.locator("details.fold")).toHaveCount(1);
  await expect(source.locator("details.fold summary")).toHaveText("4 unchanged paragraphs");
  for (const open of [
    "Dogs travel on a lead.",
    "The cafe opens at ten.",
    "Seats are not booked.",
  ]) {
    await expect(source.getByText(open, { exact: true })).toBeVisible();
  }
  const added = await source.locator("ins").allTextContents();
  expect(added.length).toBeGreaterThan(0);
  expect(added.filter((text) => /^\s|\s$/.test(text))).toEqual([]);
  expect(await axe(page)).toEqual([]);
  expect(errors).toEqual([]);
  await page.screenshot({
    path: info.outputPath(`compare-15-versions-${info.project.name}.png`),
    fullPage: true,
  });
});

// The last version inserts two words before the paragraph about dogs, and
// changes nothing before the paragraph about the islands. The other projects
// comment on the same flare at once, so each comment names its project.
test("a comment made on version 1 says that its text moved only where the latest version moved it", async ({
  page,
  context,
}, info) => {
  await signIn(context, origin, readerCookie);
  const kept = { quote: "It calls at two islands.", body: `Which two? (${info.project.name})` };
  const moved = { quote: "Dogs travel on a lead.", body: `Cats too? (${info.project.name})` };
  const cardOf = (body: string) =>
    page.locator("aside.margin article.card").filter({ hasText: body });

  await openAndSettle(page, () => page.goto(`${origin}/s/${long}?version=1`));
  for (const { quote, body } of [kept, moved]) {
    await selectInArticle(page, quote);
    const field = page.getByRole("textbox", { name: "Your comment on this text" });
    await field.fill(body);
    await field.press("Control+Enter");
    await expect(cardOf(body)).toBeVisible();
    await expect(field).toHaveCount(0);
  }

  const earlier = page.waitForResponse(
    (each) => new URL(each.url()).pathname === `/api/shares/${long}/document`,
  );
  await openAndSettle(page, () => page.goto(`${origin}/s/${long}`));
  expect((await earlier).status()).toBe(200);
  await expect(cardOf(moved.body)).toContainText(
    "Made on version 1. The text has moved since then.",
  );
  await expect(cardOf(kept.body)).toBeVisible();
  await expect(cardOf(kept.body)).not.toContainText("The text has moved");
  const marks = page.locator("main article.doc mark.anchor");
  await expect(marks.filter({ hasText: kept.quote }).first()).toBeVisible();
  await expect(marks.filter({ hasText: moved.quote }).first()).toBeVisible();
});
