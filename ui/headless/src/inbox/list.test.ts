import { describe, expect, it, vi } from "vitest";
import {
  counts,
  type InboxResult,
  type InboxRow,
  type InboxState,
  inboxList,
  isNew,
  loaded,
  PAGE_ROWS,
  shown,
  withFilter,
  withMore,
} from "./list.ts";

function row(id: string, overrides: Partial<InboxRow> = {}): InboxRow {
  return {
    id,
    title: `Flare ${id}`,
    format: "markdown",
    owner: "ana.okafor@example.com",
    version: 1,
    newComments: 0,
    comments: 0,
    respondsTo: [],
    at: "2026-11-22T11:27:00Z",
    ...overrides,
  };
}

const page = (rows: readonly InboxRow[], more = false): InboxResult => ({
  kind: "page",
  page: { rows, more },
});

const many = (count: number, overrides: Partial<InboxRow> = {}) =>
  Array.from({ length: count }, (_, index) => row(String(index), overrides));

describe("the Inbox's state", () => {
  it("an Inbox with no flare is empty", () => {
    expect(loaded({ rows: [], more: false })).toEqual({ state: "empty" });
  });

  it("an Inbox with flares lists them under All, showing the first 50", () => {
    const state = loaded({ rows: many(51), more: false });
    expect(state).toMatchObject({ state: "listed", filter: "all", limit: PAGE_ROWS, more: false });
    expect(shown(state).rows).toHaveLength(50);
    expect(shown(state).following).toBe(true);
  });

  it("an Inbox that says more are shared keeps that for the limit note", () => {
    expect(loaded({ rows: [row("a")], more: true })).toMatchObject({ more: true });
  });

  it("an Inbox with no row it can show that says more are shared lists nothing and keeps the limit note", () => {
    const state = loaded({ rows: [], more: true });
    expect(state).toEqual({
      state: "listed",
      rows: [],
      more: true,
      filter: "all",
      limit: PAGE_ROWS,
    });
    expect(shown(state)).toEqual({ rows: [], following: false });
  });

  it("Show more adds the next 50 rows, and then no more follow", () => {
    const first = loaded({ rows: many(80), more: false });
    const next = withMore(first);
    expect(shown(next).rows).toHaveLength(80);
    expect(shown(next).following).toBe(false);
    expect(shown(next).added).toBe(30);
  });

  it("a filter shows only its rows and starts again at the first 50", () => {
    const rows = [
      ...many(60),
      row("fresh", { new: "share" }),
      row("reply", { new: "response", respondsTo: [{ id: "mine", title: "Mine" }] }),
    ];
    const state = withMore(loaded({ rows, more: false }));
    const fresh = withFilter(state, "new");
    expect(fresh).toMatchObject({ filter: "new", limit: PAGE_ROWS });
    expect(shown(fresh).rows.map((each) => each.id)).toEqual(["fresh", "reply"]);
    const replies = withFilter(state, "responses");
    expect(shown(replies).rows.map((each) => each.id)).toEqual(["reply"]);
    expect(shown(withFilter(replies, "all")).rows).toHaveLength(50);
  });

  it("Show more and a filter change nothing before the Inbox lists", () => {
    const loading: InboxState = { state: "loading" };
    expect(withMore(loading)).toBe(loading);
    expect(withFilter(loading, "new")).toBe(loading);
    expect(shown(loading)).toEqual({ rows: [], following: false });
  });
});

describe("the counts", () => {
  it("count every row, the new rows and the rows that respond to the reader's flares", () => {
    const rows = [
      row("a", { new: "comments", newComments: 1 }),
      row("b", { new: "response", respondsTo: [{ id: "x", title: "X" }] }),
      row("c", { new: "share" }),
      row("d"),
      row("e", { respondsTo: [{ id: "x", title: "X" }] }),
    ];
    expect(counts(rows)).toEqual({ all: 5, new: 3, responses: 2 });
  });

  it("a row is new only when it says what is new", () => {
    expect(isNew(row("a"))).toBe(false);
    expect(isNew(row("a", { new: "version" }))).toBe(true);
  });
});

/** A load whose answers the test gives one at a time. */
function deferred() {
  const answers: ((result: InboxResult) => void)[] = [];
  const load = vi.fn(() => new Promise<InboxResult>((resolve) => answers.push(resolve)));
  const answer = async (result: InboxResult) => {
    answers.shift()?.(result);
    await Promise.resolve();
    await Promise.resolve();
  };
  return { load, answer };
}

describe("the controller", () => {
  it("loads once, tells its listeners, and filters and shows more in the page", async () => {
    const { load, answer } = deferred();
    const inbox = inboxList(load);
    const listener = vi.fn();
    inbox.subscribe(listener);
    inbox.start();
    inbox.start();
    expect(load).toHaveBeenCalledTimes(1);
    await answer(page([...many(60), row("fresh", { new: "share" })]));
    expect(inbox.getSnapshot()).toMatchObject({ state: "listed" });
    inbox.more();
    expect(shown(inbox.getSnapshot()).rows).toHaveLength(61);
    inbox.filter("new");
    expect(shown(inbox.getSnapshot()).rows).toHaveLength(1);
    expect(load).toHaveBeenCalledTimes(1);
    expect(listener).toHaveBeenCalledTimes(3);
  });

  it("a failed load is failed, and Retry loads again while a session that ended does not", async () => {
    const { load, answer } = deferred();
    const inbox = inboxList(load);
    inbox.start();
    await answer({ kind: "failed", failure: "no-answer" });
    expect(inbox.getSnapshot()).toEqual({ state: "failed", failure: "no-answer" });
    inbox.retry();
    expect(inbox.getSnapshot()).toEqual({ state: "loading" });
    await answer({ kind: "failed", failure: "signed-out" });
    expect(inbox.getSnapshot()).toEqual({ state: "failed", failure: "signed-out" });
    inbox.retry();
    expect(load).toHaveBeenCalledTimes(2);
    expect(inbox.getSnapshot()).toEqual({ state: "failed", failure: "signed-out" });
  });

  it("Retry does nothing once the Inbox lists", async () => {
    const { load, answer } = deferred();
    const inbox = inboxList(load);
    inbox.start();
    await answer(page([row("a")]));
    inbox.retry();
    expect(load).toHaveBeenCalledTimes(1);
  });
});
