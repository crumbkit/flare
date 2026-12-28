// @vitest-environment node
// `pnpm run schemas --check` is the check that keeps src/api/generated/
// equal to what kubb writes from schema/flare-api.schema.json (BASE-21).
// These tests run it on a copy of the page's package, so that editing a
// generated file here never touches the checked-in one.
import { spawnSync } from "node:child_process";
import { cpSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { afterEach, describe, expect, it } from "vitest";

const flare = resolve(import.meta.dirname, "../..");
const contract = resolve(flare, "../../schema/flare-api.schema.json");

let made: string | undefined;

afterEach(() => {
  if (made !== undefined) rmSync(made, { recursive: true, force: true });
  made = undefined;
});

/** Copies the config, the generated folder and the schema to a new folder laid out as the repository is. */
function copy(): string {
  made = mkdtempSync(join(tmpdir(), "flare-schemas-"));
  const page = join(made, "ui", "flare");
  cpSync(join(flare, "kubb.config.ts"), join(page, "kubb.config.ts"));
  cpSync(join(flare, "src", "api", "generated"), join(page, "src", "api", "generated"), {
    recursive: true,
  });
  cpSync(contract, join(made, "schema", "flare-api.schema.json"));
  symlinkSync(join(flare, "node_modules"), join(page, "node_modules"));
  return page;
}

/** Runs the check in `page` and answers its exit status. */
function check(page: string): number | null {
  const kubb = join(flare, "node_modules", ".bin", "kubb");
  const run = spawnSync(kubb, ["generate", "--no-lockfile", "--check"], {
    cwd: page,
    encoding: "utf8",
    env: { ...process.env, CI: "true", KUBB_DISABLE_TELEMETRY: "1" },
    timeout: 60_000,
  });
  return run.status;
}

describe("the generated schemas' check", () => {
  it("passes while the generated files are what kubb writes", () => {
    expect(check(copy())).toBe(0);
  });

  it("fails after a generated file is edited by hand", () => {
    const page = copy();
    const file = join(page, "src", "api", "generated", "formatSchema.ts");
    writeFileSync(file, readFileSync(file, "utf8").replace("'html'", "'htm'"));
    expect(check(page)).toBe(1);
  });

  it("fails when the generated folder holds a file that kubb did not write", () => {
    const page = copy();
    writeFileSync(join(page, "src", "api", "generated", "extraSchema.ts"), "export {};\n");
    expect(check(page)).toBe(1);
  });

  it("fails when a type of the published schema has no generated file", () => {
    const page = copy();
    rmSync(join(page, "src", "api", "generated", "teamListSchema.ts"));
    expect(check(page)).toBe(1);
  });
});
