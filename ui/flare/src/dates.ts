// The dates that flare-server writes on a page in UTC, shown again in the
// reader's own time zone. The server writes each such date as
// `<time datetime="<UTC time>" data-form="short|long">`, such as "21 Nov
// 2026" or "21 November 2026", and the menus entry, which every hosted page
// with the header loads, calls `showDates` once the page has loaded. A time
// without `data-form`, such as the usage page's, keeps its UTC text.

/** The forms a server date takes. */
type Form = "short" | "long";

function isForm(value: string | undefined): value is Form {
  return value === "short" || value === "long";
}

/**
 * The date of `at`, an RFC 3339 string, in `form` as a reader in `timeZone`
 * sees it. The default zone is the reader's own. The short form takes the
 * first three letters of the month, as the server does, because en-GB's own
 * short month for September is "Sept".
 */
export function shownDate(at: string, form: Form, timeZone?: string): string {
  const parts = new Intl.DateTimeFormat("en-GB", {
    day: "numeric",
    month: "long",
    year: "numeric",
    ...(timeZone === undefined ? {} : { timeZone }),
  }).formatToParts(Date.parse(at));
  const part = (type: Intl.DateTimeFormatPartTypes) =>
    parts.find((each) => each.type === type)?.value ?? "";
  const month = form === "short" ? part("month").slice(0, 3) : part("month");
  return `${part("day")} ${month} ${part("year")}`;
}

/**
 * Writes each `time[data-form]` in `root` again in `timeZone`, the reader's
 * own by default. A time whose `datetime` does not parse or whose form is
 * unknown keeps the server's text.
 */
export function showDates(root: ParentNode, timeZone?: string): void {
  for (const time of root.querySelectorAll<HTMLTimeElement>("time[data-form]")) {
    const form = time.dataset.form;
    if (!isForm(form) || Number.isNaN(Date.parse(time.dateTime))) continue;
    time.textContent = shownDate(time.dateTime, form, timeZone);
  }
}
