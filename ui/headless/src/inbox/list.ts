// The Inbox, as artboard 05 of Flare mockup v2 (Dra1jx7KZfqQRZJ4AfUowd,
// version 1795398722-d0da) draws it: every flare shared with the reader,
// newest activity first, under the filters All, New and Responses to mine,
// 50 rows at a time with Show more. One read gives every row, so the
// filters and Show more work in the page. The list does no I/O: the app
// gives it a `load` function that reads the Inbox (BASE-7).

/** The markup of a shared flare. */
export type InboxFormat = "markdown" | "html";

/**
 * What is new on a row since the reader last opened its flare: they never
 * opened it, a response they can open arrived, someone else commented, or
 * a newer version exists.
 */
export type InboxNew = "share" | "response" | "comments" | "version";

/** A flare the reader owns, which a row responds to. */
export interface OwnFlare {
  readonly id: string;
  readonly title: string;
}

/** One flare shared with the reader. */
export interface InboxRow {
  readonly id: string;
  readonly title: string;
  readonly format: InboxFormat;
  /** The flare's owner, by the identifier the deployment names people with. */
  readonly owner: string;
  /** The flare's latest version. */
  readonly version: number;
  /** The team it was shared through, absent when a grant names the reader. */
  readonly team?: string;
  /** What is new, absent when nothing is. */
  readonly new?: InboxNew;
  /** The new comments by others, counted to 51, when `new` is `comments`. */
  readonly newComments: number;
  /** The comments and replies that are not deleted, counted to 51. */
  readonly comments: number;
  /** The reader's own flares that this flare responds to. */
  readonly respondsTo: readonly OwnFlare[];
  /** The time of its newest activity, as an RFC 3339 string. */
  readonly at: string;
}

/** The read Inbox, and whether more flares are shared than the 500 it holds. */
export interface InboxPage {
  readonly rows: readonly InboxRow[];
  readonly more: boolean;
}

/**
 * Why the Inbox did not load. `signed-out` means the reader's session
 * ended; `no-answer` covers every failure that Retry may mend.
 */
export type InboxFailure = "signed-out" | "no-answer";

export type InboxResult =
  | { readonly kind: "page"; readonly page: InboxPage }
  | { readonly kind: "failed"; readonly failure: InboxFailure };

/** Reads the reader's Inbox. */
export type LoadInbox = () => Promise<InboxResult>;

/** Which rows the Inbox shows. */
export type InboxFilter = "all" | "new" | "responses";

/** How many rows the Inbox shows at first, and how many Show more adds. */
export const PAGE_ROWS = 50;

export type InboxState =
  | { readonly state: "loading" }
  | { readonly state: "failed"; readonly failure: InboxFailure }
  | { readonly state: "empty" }
  | {
      readonly state: "listed";
      readonly rows: readonly InboxRow[];
      readonly more: boolean;
      readonly filter: InboxFilter;
      /** How many of the filter's rows show. */
      readonly limit: number;
      /** How many rows the last Show more added, absent until one did. */
      readonly added?: number;
    };

export function isNew(row: InboxRow): boolean {
  return row.new !== undefined;
}

function respondsToMine(row: InboxRow): boolean {
  return row.respondsTo.length > 0;
}

function matches(row: InboxRow, filter: InboxFilter): boolean {
  switch (filter) {
    case "all":
      return true;
    case "new":
      return isNew(row);
    case "responses":
      return respondsToMine(row);
  }
}

/** The count of rows under each filter. */
export function counts(rows: readonly InboxRow[]): Readonly<Record<InboxFilter, number>> {
  return {
    all: rows.length,
    new: rows.filter(isNew).length,
    responses: rows.filter(respondsToMine).length,
  };
}

/**
 * The Inbox after `page` loaded. A page with no rows is empty only when no
 * more flares are shared: the server answers no rows and `more` when every
 * one of the newest 500 grants names a flare the reader lost, and the page
 * then lists nothing and keeps the note that older flares exist.
 */
export function loaded(page: InboxPage): InboxState {
  if (page.rows.length === 0 && !page.more) return { state: "empty" };
  return { state: "listed", rows: page.rows, more: page.more, filter: "all", limit: PAGE_ROWS };
}

/** The Inbox showing the rows of `filter`, from the first 50. */
export function withFilter(state: InboxState, filter: InboxFilter): InboxState {
  if (state.state !== "listed") return state;
  const { added: _, ...kept } = state;
  return { ...kept, filter, limit: PAGE_ROWS };
}

/** The Inbox showing the next 50 rows of its filter too. */
export function withMore(state: InboxState): InboxState {
  if (state.state !== "listed") return state;
  const total = state.rows.filter((row) => matches(row, state.filter)).length;
  const limit = Math.min(state.limit + PAGE_ROWS, Math.max(total, state.limit));
  return { ...state, limit, added: Math.max(0, Math.min(total, limit) - state.limit) };
}

/** The rows that show, whether more of the filter's rows follow, and what Show more added. */
export function shown(state: InboxState): {
  readonly rows: readonly InboxRow[];
  readonly following: boolean;
  readonly added?: number;
} {
  if (state.state !== "listed") return { rows: [], following: false };
  const rows = state.rows.filter((row) => matches(row, state.filter));
  const added = state.added === undefined ? {} : { added: state.added };
  return { rows: rows.slice(0, state.limit), following: rows.length > state.limit, ...added };
}

/** An Inbox that loads with `load` and tells its listeners each change. */
export interface InboxController {
  getSnapshot(): InboxState;
  subscribe(listener: () => void): () => void;
  /** Loads the Inbox, once. */
  start(): void;
  /** Loads the Inbox again after a failure that Retry may mend. */
  retry(): void;
  /** Shows the rows of `filter`. */
  filter(filter: InboxFilter): void;
  /** Shows the next 50 rows. */
  more(): void;
}

export function inboxList(load: LoadInbox): InboxController {
  let state: InboxState = { state: "loading" };
  let started = false;
  const listeners = new Set<() => void>();
  const set = (next: InboxState) => {
    state = next;
    for (const listener of listeners) listener();
  };
  const read = async () => {
    const result = await load();
    set(
      result.kind === "page" ? loaded(result.page) : { state: "failed", failure: result.failure },
    );
  };
  return {
    getSnapshot: () => state,
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    start() {
      if (started) return;
      started = true;
      void read();
    },
    retry() {
      if (state.state !== "failed" || state.failure !== "no-answer") return;
      set({ state: "loading" });
      void read();
    },
    filter(filter) {
      set(withFilter(state, filter));
    },
    more() {
      if (!shown(state).following) return;
      set(withMore(state));
    },
  };
}
