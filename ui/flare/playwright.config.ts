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
// The responses, Inbox, Shared by me, branding, versions, access request,
// sharing and usage journeys need the same server, which their own
// flare-server tests start; the branding journey's server has a brand, and
// the usage journey's has the usage page on. Every one of these journeys
// reaches its server through a TLS front whose certificate each run makes,
// and puts the session cookie in the browser's jar, because WebKit on Linux
// drops a Cookie header given as an extra request header and the browser
// keeps the server's Secure cookies only from an https origin. The journeys
// accept that certificate. They run in Chromium and in WebKit, in light, in
// dark and at 390 px wide, because readers and owners of a hosted flare use
// Safari and iPhones. The HTML journey runs in Chromium and WebKit once
// each, because a frame's sandbox and policy are the browser's to enforce.
// The program journey runs in light in Chromium, against the program of a
// release archive, which flare-cli's hosted_stores test starts with stand-in
// stores for the Release workflow.
const webkitJourneys = [
  "comments.spec.ts",
  "responses.spec.ts",
  "versions.spec.ts",
  "inbox.spec.ts",
  "mine.spec.ts",
  "brand.spec.ts",
  "sharing.spec.ts",
  "access.spec.ts",
  "usage.spec.ts",
];
const journeyOnly = process.env.FLARE_JOURNEY_ORIGIN
  ? []
  : [...webkitJourneys, "html.spec.ts", "program.spec.ts"];
const readingProject = { testIgnore: [...journeyOnly, "html.spec.ts"] };
const phone = { width: 390, height: 844 };
export default defineConfig({
  testDir: "tests/acceptance",
  testIgnore: journeyOnly,
  forbidOnly: true,
  // A failed test is never retried (BASE-12).
  retries: 0,
  reporter: process.env.CI ? "github" : "list",
  // A journey test from flare-server names its own folder with --output, so
  // journeys that run at once never empty each other's folder. A plain run
  // writes to test-results/reading.
  outputDir: "test-results/reading",
  // A trace holds the per-run server's session cookies, so CI keeps none and
  // keeps a screenshot of a failed step instead. A local run keeps the trace
  // of a failed test.
  use: {
    trace: process.env.CI ? "off" : "retain-on-failure",
    screenshot: "only-on-failure",
    ignoreHTTPSErrors: true,
  },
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
        viewport: phone,
      },
    },
    {
      name: "webkit-light",
      testMatch: webkitJourneys,
      use: { ...devices["Desktop Safari"], colorScheme: "light" },
    },
    {
      name: "webkit-dark",
      testMatch: webkitJourneys,
      use: { ...devices["Desktop Safari"], colorScheme: "dark" },
    },
    {
      name: "webkit-phone",
      testMatch: webkitJourneys,
      use: { ...devices["Desktop Safari"], colorScheme: "light", viewport: phone },
    },
    {
      name: "webkit",
      testMatch: "reading.spec.ts",
      use: { ...devices["Desktop Safari"] },
    },
    { name: "html-chromium", testMatch: "html.spec.ts", use: { ...devices["Desktop Chrome"] } },
    { name: "html-webkit", testMatch: "html.spec.ts", use: { ...devices["Desktop Safari"] } },
  ],
});
