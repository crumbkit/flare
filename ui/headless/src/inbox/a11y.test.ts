import { describe, expect, it } from "vitest";
import {
  commentCount,
  emptyFilterMessage,
  filterLabel,
  freshChip,
  inboxSummary,
  limitNote,
  navCount,
  sharedWith,
} from "./a11y.ts";

describe("the words of the Inbox", () => {
  it("the summary counts the flares and the new ones, as artboard 05 writes it", () => {
    expect(inboxSummary(7, 3)).toBe("7 flares are shared with you. 3 have something new.");
    expect(inboxSummary(1, 1)).toBe("1 flare is shared with you. 1 has something new.");
    expect(inboxSummary(4, 0)).toBe("4 flares are shared with you. Nothing is new.");
  });

  it("the filters show their counts", () => {
    expect(filterLabel("all", 7)).toBe("All 7");
    expect(filterLabel("new", 3)).toBe("New 3");
    expect(filterLabel("responses", 1)).toBe("Responses to mine 1");
  });

  it("the chip of a new row says what is new, and counts comments to 50+", () => {
    expect(freshChip("share", 0)).toEqual({ text: "new share", tone: "blue" });
    expect(freshChip("response", 0)).toEqual({ text: "new response", tone: "green" });
    expect(freshChip("comments", 1)).toEqual({ text: "1 new comment", tone: "blue" });
    expect(freshChip("comments", 4)).toEqual({ text: "4 new comments", tone: "blue" });
    expect(freshChip("comments", 51)).toEqual({ text: "50+ new comments", tone: "blue" });
    expect(freshChip("version", 0)).toEqual({ text: "new version", tone: "blue" });
  });

  it("a row with nothing new shows its comment count, to 50+", () => {
    expect(commentCount(0)).toBe("No comments");
    expect(commentCount(1)).toBe("1 comment");
    expect(commentCount(9)).toBe("9 comments");
    expect(commentCount(51)).toBe("50+ comments");
  });

  it("a row says whether it was shared with the reader or with a team", () => {
    expect(sharedWith(undefined)).toBe("shared with you");
    expect(sharedWith("harbour-ops")).toBe("team:harbour-ops");
  });

  it("the header counts the new rows and says nothing when none is new", () => {
    expect(navCount(3)).toBe("3 new");
    expect(navCount(0)).toBe("");
  });

  it("a filter with no row says so, and the limit note names the 500", () => {
    expect(emptyFilterMessage("new")).toBe("Nothing is new.");
    expect(emptyFilterMessage("responses")).toBe(
      "No flare shared with you responds to one of yours.",
    );
    expect(limitNote).toContain("500");
  });
});
