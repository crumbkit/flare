import { afterEach, describe, expect, it, vi } from "vitest";
import { shownDate, showDates } from "./dates.ts";

/** 21 November 2026 at 23:30 UTC, which is 22 November in Berlin. */
const LATE = "2026-11-21T23:30:00Z";

/** A page with one date in each form and one usage-page time, as flare-server writes them. */
const PAGE = `
<p>version 3 · <time datetime="${LATE}" data-form="short">21 Nov 2026</time></p>
<p>sent on <time datetime="${LATE}" data-form="long">21 November 2026</time>.</p>
<p>Counted at <time datetime="${LATE}">23:30 UTC on 21 November 2026</time>.</p>`;

afterEach(() => {
  document.body.innerHTML = "";
});

function texts(): string[] {
  return [...document.querySelectorAll("time")].map((time) => time.textContent ?? "");
}

describe("shownDate", () => {
  it("gives the date in the reader's zone in the short and the long form", () => {
    expect(shownDate(LATE, "short", "Europe/Berlin")).toBe("22 Nov 2026");
    expect(shownDate(LATE, "long", "Europe/Berlin")).toBe("22 November 2026");
    expect(shownDate(LATE, "short", "America/New_York")).toBe("21 Nov 2026");
    expect(shownDate(LATE, "long", "UTC")).toBe("21 November 2026");
  });

  it("shortens every month to its first three letters, as the server does", () => {
    expect(shownDate("2026-09-14T12:00:00Z", "short", "UTC")).toBe("14 Sep 2026");
    expect(shownDate("2026-09-14T12:00:00Z", "long", "UTC")).toBe("14 September 2026");
  });
});

describe("showDates", () => {
  it("rewrites each date that names its form in the reader's zone", () => {
    document.body.innerHTML = PAGE;
    showDates(document, "Europe/Berlin");
    expect(texts()).toEqual(["22 Nov 2026", "22 November 2026", "23:30 UTC on 21 November 2026"]);
  });

  it("keeps the server's text for a reader in UTC and for a time without a form", () => {
    document.body.innerHTML = PAGE;
    showDates(document, "UTC");
    expect(texts()).toEqual(["21 Nov 2026", "21 November 2026", "23:30 UTC on 21 November 2026"]);
  });

  it("keeps the server's text when the time does not parse or the form is unknown", () => {
    document.body.innerHTML = `<time datetime="soon" data-form="short">21 Nov 2026</time><time datetime="${LATE}" data-form="weekday">Saturday</time>`;
    showDates(document, "Europe/Berlin");
    expect(texts()).toEqual(["21 Nov 2026", "Saturday"]);
  });
});

describe("the menus entry", () => {
  it("shows each date that names its form in the reader's zone when the page loads", async () => {
    document.body.innerHTML = `<time datetime="${LATE}" data-form="long">not yet shown</time>`;
    vi.resetModules();
    await import("./menus.ts");
    expect(texts()).toEqual([shownDate(LATE, "long")]);
  });
});
