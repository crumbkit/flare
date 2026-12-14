import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";

// A signed-in reader in a real browser against flare-server with memory
// stores, as crates/flare-server/tests/server/compare.rs starts it. That
// test has alice share four versions of "Release notes for 0.9" with the
// reader, and passes the server's origin, the reader's session cookie and
// the flare's id. The reader opens version 1, sees the banner, opens the
// version picker, follows "Compare with the latest", sees removed and
// added words, and picks another pair with the compare form. The compare
// page loads no script, so the journey also checks that none runs there.
function setting(name: string): string {
  const value = process.env[name];
  if (value === undefined || value === "") throw new Error(`${name} is not set`);
  return value;
}

const origin = setting("FLARE_JOURNEY_ORIGIN");
const readerCookie = setting("FLARE_JOURNEY_COOKIE");
const flare = setting("FLARE_JOURNEY_FLARE");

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
  // Chromium refuses a `__Host-` cookie set through the DevTools protocol
  // for an http origin, so every request carries the session cookie as a
  // header instead.
  await context.setExtraHTTPHeaders({ Cookie: readerCookie });
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));

  await page.goto(`${origin}/s/${flare}?version=1`);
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
  await expect(page.locator(".counts")).toContainText("words added");
  expect(await axe(page)).toEqual([]);
  expect(await page.locator("script").count()).toBe(0);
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
  await expect(page.getByRole("link", { name: "Release notes for 0.9" })).toHaveAttribute(
    "href",
    `/s/${flare}`,
  );
  expect(await axe(page)).toEqual([]);
  expect(errors).toEqual([]);
});
