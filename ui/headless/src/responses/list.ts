// The list of shares that respond to a flare, as artboard 04 of Flare mockup
// v2 (Dra1jx7KZfqQRZJ4AfUowd, version 1795398722-d0da) draws it under the
// page: the newest response first, a page at a time, with Show more for the
// next. The list does no I/O: the app gives it a `load` function that reads
// one page below a cursor, or from the newest without one (BASE-7).

/** The markup of a responding share. */
export type ResponseFormat = "markdown" | "html";

/** Another flare a response also responds to, which the reader can open. */
export interface AlsoFlare {
  readonly id: string;
  readonly title: string;
}

/** One share that responds to the flare. */
export interface ResponseRow {
  readonly id: string;
  readonly title: string;
  readonly format: ResponseFormat;
  /** The response's owner, by the identifier the deployment names people with. */
  readonly owner: string;
  /** The version of the flare the response named. */
  readonly version: number;
  /** When the response named the flare, as an RFC 3339 string. */
  readonly at: string;
  readonly also: readonly AlsoFlare[];
  /** The top-level comments the response's own page shows. */
  readonly comments: number;
}

/** One page of responses, and the cursor of the next when more may follow. */
export interface ResponsePage {
  readonly rows: readonly ResponseRow[];
  readonly before?: string;
}

/**
 * Why a page did not load. `gone` means the reader can no longer open the
 * flare, so the page shows no section; `signed-out` means their session
 * ended; `no-answer` covers every failure that Retry may mend.
 */
export type LoadFailure = "gone" | "signed-out" | "no-answer";

export type LoadResult =
  | { readonly kind: "page"; readonly page: ResponsePage }
  | { readonly kind: "failed"; readonly failure: LoadFailure };

/** Reads the page below `before`, or the newest page when it is undefined. */
export type LoadResponses = (before: string | undefined) => Promise<LoadResult>;

/**
 * Where the list's next page stands: `idle` while more follow and none is
 * asked for, `loading` while one is read, `failed` when the last read failed
 * and `none` when no page follows.
 */
export type MoreState = "idle" | "loading" | "failed" | "none";

export type ResponseList =
  | { readonly state: "loading" }
  | { readonly state: "none" }
  | { readonly state: "gone" }
  | { readonly state: "failed"; readonly failure: Exclude<LoadFailure, "gone"> }
  | {
      readonly state: "listed";
      readonly rows: readonly ResponseRow[];
      readonly before?: string;
      readonly more: MoreState;
      /**
       * How many rows the last page that Show more asked for added, which
       * the section announces; absent until Show more adds a page.
       */
      readonly added?: number;
    };

/** The list after `page` loaded. */
export function pageLoaded(list: ResponseList, page: ResponsePage): ResponseList {
  const earlier = list.state === "listed" ? list.rows : [];
  const first = list.state !== "listed";
  if (first && page.rows.length === 0 && page.before === undefined) return { state: "none" };
  const rows = [...earlier, ...page.rows];
  const added = first ? {} : { added: page.rows.length };
  return page.before === undefined
    ? { state: "listed", rows, more: "none", ...added }
    : { state: "listed", rows, before: page.before, more: "idle", ...added };
}

/** The list after a page did not load for `failure`. */
export function pageFailed(list: ResponseList, failure: LoadFailure): ResponseList {
  if (failure === "gone") return { state: "gone" };
  if (list.state === "listed") {
    const { added: _, ...kept } = list;
    return { ...kept, more: "failed" };
  }
  return { state: "failed", failure };
}

/** A list that loads its pages with `load` and tells its listeners each change. */
export interface ResponsesController {
  getSnapshot(): ResponseList;
  subscribe(listener: () => void): () => void;
  /** Loads the first page, once. */
  start(): void;
  /** Loads the next page, while one follows and none is being read. */
  more(): void;
  /** Loads the first page again after it failed. */
  retry(): void;
}

export function responsesList(load: LoadResponses): ResponsesController {
  let list: ResponseList = { state: "loading" };
  let started = false;
  const listeners = new Set<() => void>();
  const set = (next: ResponseList) => {
    list = next;
    for (const listener of listeners) listener();
  };
  const read = async (before: string | undefined) => {
    const result = await load(before);
    set(result.kind === "page" ? pageLoaded(list, result.page) : pageFailed(list, result.failure));
  };
  return {
    getSnapshot: () => list,
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    start() {
      if (started) return;
      started = true;
      void read(undefined);
    },
    more() {
      if (list.state !== "listed" || list.before === undefined) return;
      if (list.more !== "idle" && list.more !== "failed") return;
      const before = list.before;
      set({ ...list, more: "loading" });
      void read(before);
    },
    retry() {
      if (list.state !== "failed") return;
      set({ state: "loading" });
      void read(undefined);
    },
  };
}
