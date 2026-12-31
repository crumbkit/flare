import { describe, expect, it } from "vitest";
import {
  addedAnnouncement,
  commandFor,
  commentCount,
  failedMessage,
  formatLabel,
  responsesSummary,
  versionLabel,
} from "./a11y.ts";

describe("the words of the responses section", () => {
  it("the summary counts the shares that respond, as artboard 04 writes it", () => {
    expect(responsesSummary(3, false)).toBe("3 shares respond to this page");
    expect(responsesSummary(1, false)).toBe("1 share responds to this page");
    expect(responsesSummary(50, true)).toBe("50+ shares respond to this page");
  });

  it("a first page with no row that says more follow counts nothing", () => {
    expect(responsesSummary(0, true)).toBe("More responses may follow");
  });

  it("a row names its format, the version it responds to and its comments", () => {
    expect(formatLabel("markdown")).toBe("Markdown");
    expect(formatLabel("html")).toBe("HTML · sandboxed");
    expect(versionLabel(3)).toBe("responds to version 3");
    expect(commentCount(0)).toBe("No comments");
    expect(commentCount(1)).toBe("1 comment");
    expect(commentCount(5)).toBe("5 comments");
    expect(commentCount(1384)).toBe("1,384 comments");
  });

  it("Show more announces how many rows it added", () => {
    expect(addedAnnouncement(1)).toBe("Added 1 response");
    expect(addedAnnouncement(50)).toBe("Added 50 responses");
    expect(addedAnnouncement(0)).toBe("Added no responses");
  });

  it("the command that responds names the page's id", () => {
    expect(commandFor("3f9c0a17e2b44d6f8a1c5b7e9d20f4a6")).toBe(
      "flare share <file> --re 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6",
    );
  });

  it("a failed load says the page above is unaffected", () => {
    expect(failedMessage).toBe(
      "The responses did not load because Flare did not answer. The page above is unaffected.",
    );
  });
});
