// The words of the responses section, as artboard 04 of Flare mockup v2
// (Dra1jx7KZfqQRZJ4AfUowd, version 1795398722-d0da) writes them. The
// messages for a failed load, Show more and the Copy button, which the
// artboard does not draw, follow the comments section's wording. Each
// binding gives these strings to the headings, live regions and buttons it
// renders, so every front end says the same thing.
import type { ResponseFormat } from "./list.ts";

export const responsesHeading = "Responses";
export const loadingStatus = "Loading responses";
export const failedMessage =
  "The responses did not load because Flare did not answer. The page above is unaffected.";
export const signedOutMessage =
  "The responses did not load because your session ended. Reload the page to sign in again.";
export const moreFailedMessage = "More responses did not load because Flare did not answer.";
export const retryText = "Retry";
export const moreText = "Show more";
export const loadingMoreText = "Loading more responses";
export const alsoText = "also responds to";
export const cliLabel = "Respond from the command line";
export const copyText = "Copy";
export const copiedText = "Copied";
export const copyFailedText = "Copy failed";

function plural(count: number, one: string, many: string): string {
  return `${count} ${count === 1 ? one : many}`;
}

/**
 * The count beside the heading, such as "3 shares respond to this page", or
 * "50+ shares respond to this page" while more pages follow. A first page
 * with no row that says more follow names no count.
 */
export function responsesSummary(shown: number, more: boolean): string {
  if (more && shown === 0) return "More responses may follow";
  if (more) return `${shown}+ shares respond to this page`;
  return shown === 1 ? "1 share responds to this page" : `${shown} shares respond to this page`;
}

export function formatLabel(format: ResponseFormat): string {
  return format === "html" ? "HTML · sandboxed" : "Markdown";
}

export function versionLabel(version: number): string {
  return `responds to version ${version}`;
}

/** The comment count at the side of a row, such as "2 comments". */
export function commentCount(comments: number): string {
  return comments === 0 ? "No comments" : plural(comments, "comment", "comments");
}

/** What the live region says after Show more added `added` rows. */
export function addedAnnouncement(added: number): string {
  return added === 0 ? "Added no responses" : `Added ${plural(added, "response", "responses")}`;
}

/** The command that shares a file in response to the page `id`. */
export function commandFor(id: string): string {
  return `flare share <file> --re ${id}`;
}
