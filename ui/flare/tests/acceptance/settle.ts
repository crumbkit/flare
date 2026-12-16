import type { Page } from "@playwright/test";

// A reading page asks the server for its comments and stores the reader's
// seen marker. When a browser leaves the page before both are answered, it
// aborts them, and WebKit logs an aborted fetch as an error "due to access
// control checks". A reader sees nothing of it, but a journey that expects
// no logged error fails, so it leaves a page only once both are answered.

/** Opens a reading page in `page` with `open`, and waits until its comments and its seen marker are answered. */
export async function openAndSettle(page: Page, open: () => Promise<unknown>): Promise<void> {
  const answered = async (method: string, path: string) => {
    const response = await page.waitForResponse(
      (each) => each.request().method() === method && new URL(each.url()).pathname.startsWith(path),
    );
    await response.finished();
    if (!response.ok()) throw new Error(`${method} ${path} answered ${response.status()}`);
  };
  await Promise.all([answered("GET", "/api/comments"), answered("PUT", "/api/seen/"), open()]);
}
