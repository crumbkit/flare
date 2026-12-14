import { defineConfig, devices } from "@playwright/test";

// The acceptance journey drives the reading page in a real browser. A
// flare-server test writes artboard 01's sample share as a reader sees it
// (the page, its policy and the stylesheet) into FLARE_READING_SAMPLE; the
// journey serves that page and the built files in dist/assets from one
// origin, so the page runs under the policy flare-server sends. It runs in
// light, in dark and at 390 px wide in Chromium, and in WebKit, because
// readers of hosted flares use Safari and iPhones.
// The comments journey needs a running flare-server with memory stores.
// flare-server's comments journey test starts the server and then this
// journey with FLARE_JOURNEY_ORIGIN set, so without it the journey is left
// out of the run.
// The responses, Inbox, Shared by me, versions and usage journeys need
// the same server, which their own flare-server tests start.
// The HTML journey needs the same server, and runs in Chromium and WebKit,
// because a frame's sandbox and policy are the browser's to enforce.
// The webkit project runs the reading page and every other journey but
// the comments journey in WebKit as well, with the same tests as the light
// project.
const journeyOnly = process.env.FLARE_JOURNEY_ORIGIN
  ? []
  : [
      "comments.spec.ts",
      "responses.spec.ts",
      "inbox.spec.ts",
      "mine.spec.ts",
      "usage.spec.ts",
      "versions.spec.ts",
      "html.spec.ts",
    ];
const readingProject = { testIgnore: [...journeyOnly, "html.spec.ts"] };
export default defineConfig({
  testDir: "tests/acceptance",
  testIgnore: journeyOnly,
  forbidOnly: true,
  // A failed test is never retried (BASE-12).
  retries: 0,
  reporter: process.env.CI ? "github" : "list",
  use: { trace: "retain-on-failure" },
  projects: [
    {
      name: "light",
      ...readingProject,
      use: { ...devices["Desktop Chrome"], colorScheme: "light" },
    },
    {
      name: "dark",
      ...readingProject,
      use: { ...devices["Desktop Chrome"], colorScheme: "dark" },
    },
    {
      name: "phone",
      ...readingProject,
      use: {
        ...devices["Desktop Chrome"],
        colorScheme: "light",
        viewport: { width: 390, height: 844 },
      },
    },
    // The comments journey passes in WebKit on macOS, but on CI's Linux
    // WebKit the comments script does not always draw its form, so it runs
    // in Chromium alone until that is found and fixed.
    {
      name: "webkit",
      testIgnore: [...readingProject.testIgnore, "comments.spec.ts"],
      use: { ...devices["Desktop Safari"], colorScheme: "light" },
    },
    { name: "html-chromium", testMatch: "html.spec.ts", use: { ...devices["Desktop Chrome"] } },
    { name: "html-webkit", testMatch: "html.spec.ts", use: { ...devices["Desktop Safari"] } },
  ],
});
