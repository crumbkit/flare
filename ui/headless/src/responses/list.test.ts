import { describe, expect, it, vi } from "vitest";
import {
  type LoadResult,
  pageFailed,
  pageLoaded,
  type ResponseList,
  type ResponsePage,
  type ResponseRow,
  responsesList,
} from "./list.ts";

function row(id: string, overrides: Partial<ResponseRow> = {}): ResponseRow {
  return {
    id,
    title: `Response ${id}`,
    format: "markdown",
    owner: "jonas.weber@example.com",
    version: 3,
    at: "2026-11-22T08:01:00Z",
    also: [],
    comments: 0,
    ...overrides,
  };
}

const page = (rows: readonly ResponseRow[], before?: string): LoadResult => ({
  kind: "page",
  page: before === undefined ? { rows } : { rows, before },
});

/** A load whose answers the test gives one at a time. */
function deferred() {
  const asked: (string | undefined)[] = [];
  const answers: ((result: LoadResult) => void)[] = [];
  const load = vi.fn((before: string | undefined) => {
    asked.push(before);
    return new Promise<LoadResult>((resolve) => answers.push(resolve));
  });
  const answer = async (result: LoadResult) => {
    answers.shift()?.(result);
    await Promise.resolve();
    await Promise.resolve();
  };
  return { load, asked, answer };
}

describe("the list's state", () => {
  it("a first page with no row is none, so the page shows no section", () => {
    expect(pageLoaded({ state: "loading" }, { rows: [] })).toEqual({ state: "none" });
  });

  it("a first page with rows is listed, with more only when it names where the next starts", () => {
    const first: ResponsePage = { rows: [row("a"), row("b")], before: "fr1.x" };
    expect(pageLoaded({ state: "loading" }, first)).toEqual({
      state: "listed",
      rows: first.rows,
      before: "fr1.x",
      more: "idle",
    });
    expect(pageLoaded({ state: "loading" }, { rows: [row("a")] })).toEqual({
      state: "listed",
      rows: [row("a")],
      more: "none",
    });
  });

  it("a short first page that names where the next starts is listed even with no row", () => {
    const state = pageLoaded({ state: "loading" }, { rows: [], before: "fr1.x" });
    expect(state).toEqual({ state: "listed", rows: [], before: "fr1.x", more: "idle" });
  });

  it("a later page adds its rows after the ones listed and says how many it added, even none", () => {
    const loadingMore: ResponseList = {
      state: "listed",
      rows: [row("a")],
      before: "fr1.x",
      more: "loading",
    };
    const next = pageLoaded(loadingMore, { rows: [row("b"), row("c")] });
    expect(next).toEqual({
      state: "listed",
      rows: [row("a"), row("b"), row("c")],
      more: "none",
      added: 2,
    });
    expect(pageLoaded(loadingMore, { rows: [] })).toMatchObject({ added: 0 });
  });

  it("a first page that failed is failed with its reason, and a later one keeps the rows", () => {
    expect(pageFailed({ state: "loading" }, "no-answer")).toEqual({
      state: "failed",
      failure: "no-answer",
    });
    const listed = pageLoaded({ state: "loading" }, { rows: [row("a")], before: "fr1.x" });
    expect(pageFailed(listed, "no-answer")).toEqual({
      state: "listed",
      rows: [row("a")],
      before: "fr1.x",
      more: "failed",
    });
  });

  it("a reader who can no longer open the page is gone, even after a page was listed", () => {
    const listed = pageLoaded({ state: "loading" }, { rows: [row("a")], before: "fr1.x" });
    expect(pageFailed(listed, "gone")).toEqual({ state: "gone" });
  });
});

describe("the list", () => {
  it("loads the first page from the newest, then Show more loads below its cursor", async () => {
    const { load, asked, answer } = deferred();
    const list = responsesList(load);
    list.start();
    expect(list.getSnapshot()).toEqual({ state: "loading" });
    await answer(page([row("a")], "fr1.one"));
    expect(list.getSnapshot().state).toBe("listed");
    list.more();
    expect(list.getSnapshot()).toMatchObject({ more: "loading" });
    await answer(page([row("b")]));
    expect(asked).toEqual([undefined, "fr1.one"]);
    expect(list.getSnapshot()).toMatchObject({ rows: [row("a"), row("b")], more: "none" });
  });

  it("starts once however often it is asked, and asks for more only while more follow", async () => {
    const { load, answer } = deferred();
    const list = responsesList(load);
    list.start();
    list.start();
    list.more();
    expect(load).toHaveBeenCalledTimes(1);
    await answer(page([row("a")]));
    list.more();
    expect(load).toHaveBeenCalledTimes(1);
  });

  it("Retry after a failed first page loads it again, and tells each listener", async () => {
    const { load, answer } = deferred();
    const list = responsesList(load);
    const listener = vi.fn();
    const stop = list.subscribe(listener);
    list.start();
    await answer({ kind: "failed", failure: "no-answer" });
    expect(list.getSnapshot()).toEqual({ state: "failed", failure: "no-answer" });
    list.retry();
    expect(list.getSnapshot()).toEqual({ state: "loading" });
    await answer(page([row("a")]));
    expect(list.getSnapshot().state).toBe("listed");
    expect(listener).toHaveBeenCalledTimes(3);
    stop();
    list.retry();
    expect(listener).toHaveBeenCalledTimes(3);
  });

  it("Show more after a failed later page asks again below the same cursor", async () => {
    const { load, asked, answer } = deferred();
    const list = responsesList(load);
    list.start();
    await answer(page([row("a")], "fr1.one"));
    list.more();
    await answer({ kind: "failed", failure: "no-answer" });
    expect(list.getSnapshot()).toMatchObject({ more: "failed", rows: [row("a")] });
    list.more();
    expect(asked).toEqual([undefined, "fr1.one", "fr1.one"]);
  });
});
