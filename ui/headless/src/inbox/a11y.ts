// The words of the Inbox, as artboard 05 of Flare mockup v2
// (Dra1jx7KZfqQRZJ4AfUowd, version 1795398722-d0da) writes them. The
// messages for loading, a failed load, an empty Inbox, an empty filter, the
// 500 limit, Show more and "new version", which the artboard does not
// draw, follow the responses section's wording. Each binding gives these
// strings to the headings, live regions and buttons it renders, so every
// front end says the same thing.
import type { InboxFilter, InboxNew } from "./list.ts";

export const inboxHeading = "Inbox";
export const loadingStatus = "Loading the Inbox";
export const failedMessage = "The Inbox did not load because Flare did not answer.";
export const signedOutMessage =
  "The Inbox did not load because your session ended. Reload the page to sign in again.";
export const emptyMessage =
  "No flare is shared with you yet. A flare someone shares with you shows here.";
export const retryText = "Retry";
export const moreText = "Show more";
export const filtersLabel = "Show";
export const listLabel = "Flares shared with you";
export const newDotLabel = "New";
export const respondsToText = "responds to your";
export const limitNote =
  "Only the 500 flares most recently shared with you show here. flare search finds older ones.";

/** The most comments a row counts before it says 50+. */
const COUNTED = 50;

function plural(count: number, one: string, many: string): string {
  return `${count} ${count === 1 ? one : many}`;
}

/** A count of comments, written 50+ past 50. */
function counted(count: number, one: string, many: string): string {
  return count > COUNTED ? `${COUNTED}+ ${many}` : plural(count, one, many);
}

/** The line under the heading, such as "7 flares are shared with you. 3 have something new." */
export function inboxSummary(total: number, fresh: number): string {
  const shared =
    total === 1 ? "1 flare is shared with you." : `${total} flares are shared with you.`;
  if (fresh === 0) return `${shared} Nothing is new.`;
  return `${shared} ${fresh} ${fresh === 1 ? "has" : "have"} something new.`;
}

const FILTER_NAMES: Readonly<Record<InboxFilter, string>> = {
  all: "All",
  new: "New",
  responses: "Responses to mine",
};

/** A filter with its count, such as "New 3". */
export function filterLabel(filter: InboxFilter, count: number): string {
  return `${FILTER_NAMES[filter]} ${count}`;
}

/** What a filter with no row says. */
export function emptyFilterMessage(filter: Exclude<InboxFilter, "all">): string {
  return filter === "new"
    ? "Nothing is new."
    : "No flare shared with you responds to one of yours.";
}

/** The chip of a new row: what is new, and its colour on artboard 05. */
export function freshChip(
  fresh: InboxNew,
  newComments: number,
): { readonly text: string; readonly tone: "blue" | "green" } {
  switch (fresh) {
    case "share":
      return { text: "new share", tone: "blue" };
    case "response":
      return { text: "new response", tone: "green" };
    case "comments":
      return { text: counted(newComments, "new comment", "new comments"), tone: "blue" };
    case "version":
      return { text: "new version", tone: "blue" };
  }
}

/** The comment count at the side of a row with nothing new, such as "4 comments". */
export function commentCount(comments: number): string {
  return comments === 0 ? "No comments" : counted(comments, "comment", "comments");
}

/** Who a row was shared with: the reader, or the team the grant names. */
export function sharedWith(team: string | undefined): string {
  return team === undefined ? "shared with you" : `team:${team}`;
}

/** The count beside the header's Inbox link, empty when nothing is new. */
export function navCount(fresh: number): string {
  return fresh === 0 ? "" : `${fresh} new`;
}

/** What the live region says after Show more added `added` rows. */
export function addedAnnouncement(added: number): string {
  return `Added ${plural(added, "flare", "flares")}`;
}
