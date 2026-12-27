import { describe, expect, it } from "vitest";
import { shownTime } from "./format.ts";

describe("the time of a post", () => {
  const now = Date.parse("2026-11-23T10:00:00Z");

  it("shows the day, the month and the time of day in the reader's zone", () => {
    expect(shownTime("2026-11-21T16:02:00Z", now, "UTC")).toBe("21 Nov, 16:02");
    expect(shownTime("2026-11-21T16:02:00Z", now, "Asia/Tokyo")).toBe("22 Nov, 01:02");
  });

  it("says just now for a post from the last minute", () => {
    expect(shownTime("2026-11-23T09:59:30Z", now, "UTC")).toBe("just now");
    expect(shownTime("2026-11-23T09:58:59Z", now, "UTC")).toBe("23 Nov, 09:58");
  });
});
