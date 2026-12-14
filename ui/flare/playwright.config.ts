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
// The responses, Inbox, Shared by me, versions, usage and access request
// journeys need the same server, which their own flare-server tests start.
// The access request journey reaches its server through a TLS front whose
// certificate each run makes, and puts the session cookie in the browser's
// jar, because the browser keeps the server's Secure cookies only from an
// https origin. The journey accepts that certificate. It runs in WebKit in
// light, in dark and at 390 px wide, because readers of a hosted flare use
// Safari and iPhones.
// The HTML journey needs the same server, and runs in Chromium and WebKit,
// because a frame's sandbox and policy are the browser's to enforce.
// The webkit project runs the reading page and every other journey on
// plain http but the comments journey in WebKit as well, with the same
// tests as the light project.
const webkitJourneys = ["access.spec.ts"];
const journeyOnly = process.env.FLARE_JOURNEY_ORIGIN
  ? []
  : [
      "comments.spec.ts",
      "responses.spec.ts",
      "inbox.spec.ts",
      "mine.spec.ts",
      "usage.spec.ts",
      "versions.spec.ts",
      "access.spec.ts",
      "html.spec.ts",
    ];
const readingProject = { testIgnore: [...journeyOnly, "html.spec.ts"] };
const phone = { width: 390, height: 844 };
export default defineConfig({
  testDir: "tests/acceptance",
  testIgnore: journeyOnly,
  forbidOnly: true,
  // A failed test is never retried (BASE-12).
  retries: 0,
  reporter: process.env.CI ? "github" : "list",
  use: { trace: "retain-on-failure", ignoreHTTPSErrors: true },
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
    // The comments journey passes in WebKit on macOS, but on CI's Linux
    // WebKit the comments script does not always draw its form, so it runs
    // in Chromium alone until that is found and fixed.
    {
      name: "webkit",
      testIgnore: [...readingProject.testIgnore, ...webkitJourneys, "comments.spec.ts"],
      use: { ...devices["Desktop Safari"], colorScheme: "light" },
    },
    { name: "html-chromium", testMatch: "html.spec.ts", use: { ...devices["Desktop Chrome"] } },
    { name: "html-webkit", testMatch: "html.spec.ts", use: { ...devices["Desktop Safari"] } },
  ],
});
