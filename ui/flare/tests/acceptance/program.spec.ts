import { expect, type Page, test } from "@playwright/test";
import { signIn } from "./session.ts";

// The scripts that one `flare` program holds, in a real browser against
// `flare serve` as a hosted site, as flare-cli's
// tests/hosted_stores/scripts.rs starts it behind a TLS front. The Release
// workflow runs it on the program of a release archive. The other journeys
// check how each part behaves; this one checks that the program serves the
// scripts: the owner comments and opens the Share dialog, and the reader
// sees the shared flare's row in the Inbox. A program without the scripts
// draws none of the three, so each part fails on it.
function setting(name: string): string {
  const value = process.env[name];
  if (value === undefined || value === "") throw new Error(`${name} is not set`);
  return value;
}

const origin = setting("FLARE_JOURNEY_ORIGIN");
const owner = setting("FLARE_JOURNEY_COOKIE");
const reader = setting("FLARE_JOURNEY_READER_COOKIE");
const share = setting("FLARE_JOURNEY_SHARE");
const title = setting("FLARE_JOURNEY_TITLE");

// A program without the scripts draws no control to wait for, so each part
// gives up after 5 seconds, and nextest, which stops a test after 60, prints
// the report of all three.
test.use({ actionTimeout: 5_000 });

/** Collects each error the page logs and each script the server did not give. */
function watch(page: Page): string[] {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(message.text());
  });
  page.on("response", (response) => {
    if (response.url().includes("/flare/assets/") && !response.ok()) {
      errors.push(`${response.url()} answered ${response.status()}`);
    }
  });
  return errors;
}

test("the comments section draws and stores a comment", async ({ page, context }) => {
  await signIn(context, origin, owner);
  const errors = watch(page);
  await page.goto(`${origin}/s/${share}`);
  const section = page.getByRole("region", { name: "Comments" });
  await section
    .getByRole("textbox", { name: "Comment on the whole page" })
    .fill("Does the two o'clock sail?");
  await section.getByRole("button", { name: "Comment" }).click();
  await expect(section.getByRole("status").filter({ hasText: "Comment sent" })).toHaveCount(1);
  await page.reload();
  await expect(
    section.getByRole("article").filter({ hasText: "Does the two o'clock sail?" }),
  ).toBeVisible();
  expect(errors).toEqual([]);
});

test("the Inbox draws a row for a flare shared with the reader", async ({ page, context }) => {
  await signIn(context, origin, reader);
  const errors = watch(page);
  await page.goto(`${origin}/inbox`);
  const list = page.getByRole("list", { name: "Flares shared with you" });
  await expect(list.getByRole("listitem").filter({ hasText: title })).toBeVisible();
  expect(errors).toEqual([]);
});

test("the Share button opens the sharing dialog", async ({ page, context }) => {
  await signIn(context, origin, owner);
  const errors = watch(page);
  await page.goto(`${origin}/s/${share}`);
  await page.locator(".share-open").click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByRole("combobox", { name: "Add people or teams" })).toBeFocused();
  await expect(
    dialog.getByRole("list", { name: "Who can read it" }).getByText("bea@example.com"),
  ).toBeVisible();
  expect(errors).toEqual([]);
});
