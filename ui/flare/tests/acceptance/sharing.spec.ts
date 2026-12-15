import AxeBuilder from "@axe-core/playwright";
import { expect, type Locator, type Page, test } from "@playwright/test";
import { signIn } from "./session.ts";

// The owner of a flare shares it from the sharing dialog in a real browser
// against flare-server with memory stores, as
// crates/flare-server/tests/server/sharing_dialog.rs starts it behind a TLS
// front. It runs in Chromium and in WebKit. That test shares one flare with
// nobody for each project (light, dark and phone in each browser),
// creates the owner's team `design` with one other member, and gives the
// server's origin, the owner's session cookie and the flares' ids by
// project. The owner opens the dialog, adds a person and shares, sees Done,
// shares with the team and everyone, removes the person's grant, removes
// the team's grant with the keyboard alone and closes the dialog with
// Escape. axe checks the open dialog, and a serious or critical violation
// fails the journey. With FLARE_JOURNEY_SHOTS set, the light project saves a
// screenshot of each state there.
function setting(name: string): string {
  const value = process.env[name];
  if (value === undefined || value === "") throw new Error(`${name} is not set`);
  return value;
}

const origin = setting("FLARE_JOURNEY_ORIGIN");
const ownerCookie = setting("FLARE_JOURNEY_COOKIE");
const shots = process.env.FLARE_JOURNEY_SHOTS || undefined;
/** The flare of each project, from pairs such as `light:<id>`. */
const shares = new Map<string, string>();
for (const pair of setting("FLARE_JOURNEY_SHARES").split(",")) {
  const [project, id] = pair.split(":");
  if (project !== undefined && id !== undefined) shares.set(project, id);
}

/** Whether `target` has the page's focus. */
function focused(target: Locator): Promise<boolean> {
  return target.evaluate((element) => element === document.activeElement);
}

/** Presses Tab until `target` has focus, failing after 30 presses. */
async function tabTo(page: Page, target: Locator): Promise<void> {
  for (let presses = 0; presses < 30; presses += 1) {
    if (await focused(target)) return;
    await page.keyboard.press("Tab");
  }
  throw new Error("Tab never reached the control");
}

/** The serious and critical axe violations in the open dialog. */
async function axe(page: Page): Promise<string[]> {
  const report = await new AxeBuilder({ page }).include(".sharing").analyze();
  return report.violations
    .filter((violation) => violation.impact === "serious" || violation.impact === "critical")
    .flatMap((violation) =>
      violation.nodes.map((node) => `${violation.id}: ${node.target.join(" ")}`),
    );
}

test("an owner adds a person, shares, sees Done, shares with a team and everyone and removes a grant", async ({
  page,
  context,
}, info) => {
  const share = shares.get(info.project.name);
  if (share === undefined) throw new Error(`no flare for ${info.project.name}`);
  const snap = async (name: string, target: Page | Locator) => {
    if (shots !== undefined && info.project.name === "light") {
      await target.screenshot({ path: `${shots}/${name}.png` });
    }
  };
  await signIn(context, origin, ownerCookie);
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.goto(`${origin}/s/${share}`);

  const opener = page.locator(".share-open");
  // The Share button sits just before the reader's initials, on their row,
  // and the initials stay at the header's right end, inside the screen.
  await expect(opener).toBeVisible();
  const button = await opener.boundingBox();
  const initials = await page.locator("summary.who").boundingBox();
  const width = page.viewportSize()?.width ?? 0;
  if (button === null || initials === null) throw new Error("the header has no Share or initials");
  expect(button.x + button.width).toBeLessThanOrEqual(initials.x);
  expect(Math.abs(button.y + button.height / 2 - (initials.y + initials.height / 2))).toBeLessThan(
    8,
  );
  expect(button.x).toBeGreaterThanOrEqual(0);
  expect(initials.x + initials.width).toBeLessThanOrEqual(width);
  await opener.click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByRole("combobox", { name: "Add people or teams" })).toBeFocused();
  await expect(dialog.getByText("Only you can read it now.")).toBeVisible();
  await expect(dialog.getByRole("checkbox")).toBeVisible();
  await snap("1-fresh-dialog", page);
  expect(await axe(page)).toEqual([]);

  // A click on the backdrop keeps focus in the dialog and leaves it open,
  // so Escape still closes it. At 390 px the dialog is a sheet that covers
  // the backdrop, so the phone projects have none to click.
  const field = dialog.getByRole("combobox");
  if (page.viewportSize()?.width === 390) {
    const sheet = await dialog.boundingBox();
    expect(sheet?.x).toBe(0);
  } else {
    await page.locator(".sharing .stage").click({ position: { x: 5, y: 5 } });
    await expect(dialog).toBeVisible();
    await expect(field).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(opener).toBeFocused();
    await opener.click();
    await expect(field).toBeFocused();
  }
  // A click on the text under the dialog's heading keeps focus in the
  // dialog too, and Tab from there goes to the dialog's first control.
  await dialog.getByText("Only you can read it now.").click();
  expect(await dialog.evaluate((element) => element.contains(document.activeElement))).toBe(true);
  // A letter key then draws no focus ring around the whole dialog, while the
  // control Tab reaches keeps its own ring.
  await page.keyboard.press("a");
  await expect(dialog).toBeFocused();
  expect(await dialog.evaluate((element) => getComputedStyle(element).outlineStyle)).toBe("none");
  await page.keyboard.press("Tab");
  const close = dialog.getByRole("button", { name: "Close" });
  await expect(close).toBeFocused();
  expect(await close.evaluate((element) => getComputedStyle(element).outlineStyle)).not.toBe(
    "none",
  );
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(opener).toBeFocused();
  await opener.click();
  await expect(field).toBeFocused();

  await field.fill("de");
  const list = dialog.getByRole("listbox", { name: "Suggestions" });
  await expect(list.getByRole("option", { name: /team:design/ })).toBeVisible();
  await expect(list.getByRole("option", { name: /Use "de" as typed/ })).toBeVisible();
  await snap("5-typed-suggestion", page);
  expect(await axe(page)).toEqual([]);
  await field.press("Escape");
  await expect(list).toHaveCount(0);

  await field.fill("bob@example.com");
  await field.press("Enter");
  await dialog.getByRole("button", { name: "Share with 1" }).click();
  await expect(dialog.getByRole("button", { name: "Done" })).toBeVisible();
  const grants = dialog.getByRole("list", { name: "Who can read it" });
  await expect(grants.getByText("bob@example.com")).toBeVisible();

  await field.fill("team:design");
  await field.press("Enter");
  await dialog.getByRole("checkbox").check();
  await dialog.getByRole("button", { name: "Share with 1 and everyone" }).click();
  await expect(dialog.getByRole("button", { name: "Done" })).toBeVisible();
  await expect(grants.getByText(/^2 members\. Added by you,/)).toBeVisible();
  await expect(dialog.getByRole("checkbox")).toHaveCount(0);
  await snap("2-team-row-members", grants);
  await snap("3-everyone-box-hidden", page);

  const copy = dialog.getByRole("button", { name: "Copy link" });
  const box = await copy.boundingBox();
  expect(box?.height ?? 0).toBeLessThan(24);
  await snap("4-copy-link", dialog.locator(".dlg-foot"));

  await grants.getByRole("button", { name: "Remove bob@example.com" }).click();
  await grants.getByRole("button", { name: "Remove", exact: true }).click();
  await expect(
    grants.getByText("Removed. bob@example.com can no longer open this flare."),
  ).toBeVisible();
  expect(await axe(page)).toEqual([]);

  // The keyboard alone shares and removes, starting from the removed
  // person's status line: Tab to the field, pick a person, Tab to Share and
  // press Enter, which moves focus to Done. Then Tab to the team's Remove
  // and press Enter, which moves focus to the confirming Remove; Enter again
  // moves focus to the row's status line. Focus stays in the dialog, so
  // Escape closes it.
  await expect(
    grants.getByText("Removed. bob@example.com can no longer open this flare."),
  ).toBeFocused();
  await tabTo(page, field);
  await page.keyboard.type("carol@example.com");
  await page.keyboard.press("Enter");
  const shareButton = dialog.getByRole("button", { name: "Share with 1" });
  await tabTo(page, shareButton);
  await page.keyboard.press("Enter");
  await expect(dialog.getByRole("button", { name: "Done" })).toBeFocused();
  const remove = grants.getByRole("button", { name: "Remove team:design" });
  await tabTo(page, remove);
  await expect(remove).toBeFocused();
  await page.keyboard.press("Enter");
  const confirm = grants.getByRole("button", { name: "Remove", exact: true });
  await expect(confirm).toBeFocused();
  await expect(confirm).toHaveAccessibleDescription(
    "Remove access for team:design? They can no longer open this flare.",
  );
  await page.keyboard.press("Enter");
  await expect(
    grants.getByText("Removed. team:design can no longer open this flare."),
  ).toBeFocused();
  expect(await dialog.evaluate((element) => element.contains(document.activeElement))).toBe(true);
  expect(await axe(page)).toEqual([]);
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(opener).toBeFocused();
  expect(errors).toEqual([]);
});
