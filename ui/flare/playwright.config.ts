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
// The responses, Inbox, Shared by me, versions, access request and sharing
// journeys need the same server, which their own flare-server tests start.
// The access request and sharing journeys reach their server through a
// TLS front whose certificate each run makes, and put the session cookie in
// the browser's jar, because WebKit on Linux drops a Cookie header given as
// an extra request header and the browser keeps the server's Secure cookies
// only from an https origin. The journeys accept that certificate. They
// also run in WebKit, in light, in dark and at 390 px wide, because readers
// and owners of a hosted flare use Safari and iPhones.
// The HTML journey needs the same server, and runs in Chromium and WebKit,
// because a frame's sandbox and policy are the browser's to enforce.
const webkitJourneys = ["access.spec.ts", "sharing.spec.ts"];
const journeyOnly = process.env.FLARE_JOURNEY_ORIGIN
  ? []
  : [
      "comments.spec.ts",
      "responses.spec.ts",
      "inbox.spec.ts",
      "mine.spec.ts",
      "sharing.spec.ts",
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
    // The server journeys send the session cookie as a header. On CI's
    // Linux WebKit their pages draw as signed out, though they pass in
    // WebKit on macOS, so WebKit runs the reading journey alone until that
    // is found and fixed.
    {
      name: "webkit",
      testMatch: "reading.spec.ts",
      use: { ...devices["Desktop Safari"] },
    },
    { name: "html-chromium", testMatch: "html.spec.ts", use: { ...devices["Desktop Chrome"] } },
    { name: "html-webkit", testMatch: "html.spec.ts", use: { ...devices["Desktop Safari"] } },
  ],
});
