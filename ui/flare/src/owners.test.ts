// BASE-7: each effect of ui/ has one owning module. Biome's
// noRestrictedGlobals refuses a bare global outside its owner, but a
// suppression comment (biome-ignore) turns it off for one line, so this test reads the
// text of every shipped file of the three packages as well. It reads text
// and resolves no names, so it misses a call through another spelling,
// such as a renamed global or `globalThis.fetch`.
import { readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { describe, expect, it } from "vitest";

// Vitest runs each package's tests from the package's folder, ui/flare,
// and jsdom gives import.meta.url no file scheme.
const UI = join(process.cwd(), "..");
const PACKAGES = ["flare/src", "react/src", "headless/src"];

/**
 * Each effect, the call texts that perform it, and the one file allowed
 * them, or none when @crumbkit/web performs the effect (the clipboard and
 * the clock) or nothing does (storage and the console). A text is a string,
 * or a pattern where a plain string would also match another name, as
 * `fetch(` matches `refetch(`.
 */
const EFFECTS = [
  { effect: "the network", calls: [/(?<![\w.])fetch\(/], owner: "flare/src/api/client.ts" },
  { effect: "storage", calls: ["localStorage", "sessionStorage"], owner: undefined },
  { effect: "the clipboard", calls: ["navigator."], owner: undefined },
  {
    effect: "the clock",
    calls: ["Date.now", "performance.now", "setTimeout", "setInterval", "requestAnimationFrame"],
    owner: undefined,
  },
  { effect: "the console", calls: ["console."], owner: undefined },
] as const;

/** A test, or a module that only tests import, may stub or read an effect. */
function shipped(name: string): boolean {
  return /\.tsx?$/.test(name) && !/\.test(-d)?\.tsx?$/.test(name) && !/^test[A-Z]/.test(name);
}

function files(directory: string): string[] {
  return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const path = join(directory, entry.name);
    if (entry.isDirectory()) return files(path);
    return shipped(entry.name) ? [relative(UI, path)] : [];
  });
}

const SHIPPED = PACKAGES.flatMap((name) => files(join(UI, name)));

describe("each effect of ui/ has one owning module (BASE-7)", () => {
  it("finds the shipped files of all three packages", () => {
    expect(SHIPPED).toContain("flare/src/copy.ts");
    expect(SHIPPED).toContain("react/src/useComposer.ts");
    expect(SHIPPED.some((file) => file.startsWith("headless/src/"))).toBe(true);
  });

  for (const { effect, calls, owner } of EFFECTS) {
    it(`only ${owner ?? "no file"} performs ${effect}`, () => {
      const callers = SHIPPED.filter((file) => {
        const text = readFileSync(join(UI, file), "utf8");
        return calls.some((call: string | RegExp) =>
          typeof call === "string" ? text.includes(call) : call.test(text),
        );
      });
      expect(callers).toEqual(owner === undefined ? [] : [owner]);
    });
  }
});
