// The seen entry, which every reading page whose head the server read
// loads. Once the page has loaded it stores the reader's seen marker: the
// share, the activity cursor and the version the server wrote on the body's
// data attributes. The flare then stops showing as new in the reader's
// Inbox. A page with no marker data, or a write that fails, stores nothing
// and shows nothing.
import { markSeen } from "./api/inbox.ts";

type Mark = (flare: string, cursor: string, version: number) => Promise<boolean>;

/** Stores the marker that `body` names with `mark`, and answers whether it was stored. */
export async function storeSeen(body: HTMLElement, mark: Mark): Promise<boolean> {
  const { seenFlare: flare, seenCursor: cursor, seenVersion } = body.dataset;
  const version = Number(seenVersion);
  if (!flare || !cursor || !Number.isInteger(version) || version < 1) return false;
  return mark(flare, cursor, version);
}

function store() {
  void storeSeen(document.body, markSeen);
}

if (typeof document !== "undefined" && document.body?.dataset.seenFlare) {
  if (document.readyState === "complete") store();
  else window.addEventListener("load", store, { once: true });
}
