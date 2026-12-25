// @vitest-environment node
import { afterEach, describe, expect, it, vi } from "vitest";

// The Playwright config reads CI when it is imported, so each case stubs the
// variable and imports a fresh copy of the module.
async function configUnder(ci: string | undefined) {
  vi.resetModules();
  vi.stubEnv("CI", ci);
  const { default: config } = await import("../playwright.config.ts");
  return config;
}

describe("the Playwright config", () => {
  afterEach(() => {
    vi.unstubAllEnvs();
  });

  it("keeps no trace under CI and keeps a screenshot of a failed step", async () => {
    const config = await configUnder("1");
    expect(config.use?.trace).toBe("off");
    expect(config.use?.screenshot).toBe("only-on-failure");
  });

  it("keeps the trace of a failed test on a local run", async () => {
    const config = await configUnder(undefined);
    expect(config.use?.trace).toBe("retain-on-failure");
  });

  it("writes a plain run's files to its own folder, which no journey test empties", async () => {
    const config = await configUnder(undefined);
    expect(config.outputDir).toBe("test-results/reading");
  });
});
