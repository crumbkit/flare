// @vitest-environment node
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { built } from "../size-budget.ts";

describe("the size budgets' file patterns", () => {
  let dir: string | undefined;
  afterEach(() => {
    if (dir) rmSync(dir, { recursive: true, force: true });
  });

  function distWith(...files: string[]): string {
    dir = mkdtempSync(join(tmpdir(), "flare-size-"));
    mkdirSync(join(dir, "dist", "assets"), { recursive: true });
    for (const file of files) writeFileSync(join(dir, "dist", "assets", file), "x");
    return dir;
  }

  it("refuses a pattern that matches no built file, even beside one that does", () => {
    const cwd = distWith("reading-abc.js");
    expect(() => built(["dist/assets/reading-*.js", "dist/assets/comments-*.js"], cwd)).toThrow(
      "dist/assets/comments-*.js matches no built file",
    );
  });

  it("passes patterns that each match a built file", () => {
    const cwd = distWith("reading-abc.js", "comments-def.js");
    const patterns = ["dist/assets/reading-*.js", "dist/assets/comments-*.js"];
    expect(built(patterns, cwd)).toEqual(patterns);
  });
});
