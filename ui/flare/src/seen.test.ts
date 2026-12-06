import { describe, expect, it, vi } from "vitest";
import { storeSeen } from "./seen.ts";

function body(attributes: Record<string, string>): HTMLElement {
  const element = document.createElement("body");
  for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value);
  return element;
}

describe("the seen entry", () => {
  it("stores the marker the reading page names", async () => {
    const mark = vi.fn(async () => true);
    const page = body({
      "data-seen-flare": "f1",
      "data-seen-cursor": "fc1.AAAAAAAAACo",
      "data-seen-version": "3",
    });
    expect(await storeSeen(page, mark)).toBe(true);
    expect(mark).toHaveBeenCalledWith("f1", "fc1.AAAAAAAAACo", 3);
  });

  it("a page that names no marker, or a malformed version, stores nothing", async () => {
    const mark = vi.fn(async () => true);
    expect(await storeSeen(body({}), mark)).toBe(false);
    const malformed = body({
      "data-seen-flare": "f1",
      "data-seen-cursor": "fc1.AAAAAAAAACo",
      "data-seen-version": "three",
    });
    expect(await storeSeen(malformed, mark)).toBe(false);
    expect(mark).not.toHaveBeenCalled();
  });
});
