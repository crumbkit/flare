// How the time of a post shows, as the comment parts mockup draws it, such
// as "21 Nov, 16:02". A comment's author shows by the initials of
// ../initials.ts beside their identifier.

/** How long after a post its time still shows as "just now". */
const JUST_NOW_MS = 60_000;

/**
 * The time of a post stored at `at`, an RFC 3339 string, as a reader in
 * `timeZone` sees it at `now`. The default zone is the reader's own.
 */
export function shownTime(at: string, now: number, timeZone?: string): string {
  const time = Date.parse(at);
  if (now - time < JUST_NOW_MS) return "just now";
  const parts = new Intl.DateTimeFormat("en-GB", {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
    hourCycle: "h23",
    ...(timeZone === undefined ? {} : { timeZone }),
  }).formatToParts(time);
  const part = (type: Intl.DateTimeFormatPartTypes) =>
    parts.find((each) => each.type === type)?.value ?? "";
  return `${part("day")} ${part("month")}, ${part("hour")}:${part("minute")}`;
}
