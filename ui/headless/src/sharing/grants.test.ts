import { describe, expect, it } from "vitest";
import {
  type GrantEntry,
  type GrantListResult,
  grantList,
  type RevokeResult,
  revokeBody,
  rowsOf,
} from "./grants.ts";

const entry = (overrides: Partial<GrantEntry>): GrantEntry => ({
  grantee: "ana@example.org",
  kind: "person",
  role: "reader",
  state: "active",
  grantedBy: "alex@example.org",
  created: "2026-11-24T10:00:00Z",
  ...overrides,
});

const listed = (items: readonly GrantEntry[]): GrantListResult => ({
  kind: "listed",
  list: { items, everyone: { available: true, audience: "example.org", refusal: undefined } },
});

/** A promise and the function that settles it. */
function deferred<T>() {
  let settle: (value: T) => void = () => undefined;
  const promise = new Promise<T>((resolve) => {
    settle = resolve;
  });
  return { promise, settle };
}

// biome-ignore lint/style/noRestrictedGlobals: BASE-7: the test waits one turn of the event loop.
const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("rowsOf", () => {
  it("lets the owner remove any grant whose grantee it can name", () => {
    const rows = rowsOf(
      [
        entry({}),
        entry({ grantee: "ben@example.org", role: "admin" }),
        entry({ grantee: "team:*", kind: "team" }),
      ],
      true,
    );
    expect(rows.map((row) => row.removable)).toEqual([true, true, false]);
  });

  it("lets an admin remove only Reader grants", () => {
    const rows = rowsOf([entry({}), entry({ grantee: "ben@example.org", role: "admin" })], false);
    expect(rows.map((row) => row.removable)).toEqual([true, false]);
  });

  it("keys an everyone grant as everyone", () => {
    const [row] = rowsOf(
      [entry({ grantee: "everyone", kind: "everyone", audience: "example.org" })],
      true,
    );
    expect(row?.key).toBe("everyone");
  });
});

describe("revokeBody", () => {
  it("names a person, a team or everyone in with", () => {
    expect(revokeBody(entry({}))).toEqual({ with: ["ana@example.org"] });
    expect(revokeBody(entry({ grantee: "team:planning", kind: "team" }))).toEqual({
      with: ["team:planning"],
    });
    expect(revokeBody(entry({ grantee: "everyone", kind: "everyone" }))).toEqual({
      with: ["everyone"],
    });
  });
});

describe("grantList", () => {
  it("lists the grants it loads, and offers Retry after a load that failed", async () => {
    let answer: GrantListResult = { kind: "failed" };
    const list = grantList(
      async () => answer,
      async () => ({ kind: "revoked" }),
      true,
    );
    list.start();
    await flush();
    expect(list.getSnapshot().state).toBe("failed");
    answer = listed([entry({})]);
    list.retry();
    await flush();
    const state = list.getSnapshot();
    expect(state.state === "listed" && state.rows.map((row) => row.key)).toEqual([
      "ana@example.org",
    ]);
  });

  it("asks in the row before it removes, and Keep leaves the grant", async () => {
    const list = grantList(
      async () => listed([entry({})]),
      async () => ({ kind: "revoked" }),
      true,
    );
    list.start();
    await flush();
    list.ask("ana@example.org");
    expect(list.removal("ana@example.org")).toBe("confirming");
    list.keep("ana@example.org");
    expect(list.removal("ana@example.org")).toBe("idle");
  });

  it("removes a confirmed grant and marks its row removed", async () => {
    const sent: unknown[] = [];
    const gate = deferred<RevokeResult>();
    const list = grantList(
      async () => listed([entry({})]),
      (body) => {
        sent.push(body);
        return gate.promise;
      },
      true,
    );
    list.start();
    await flush();
    list.ask("ana@example.org");
    list.confirm("ana@example.org");
    expect(list.removal("ana@example.org")).toBe("removing");
    gate.settle({ kind: "revoked" });
    await flush();
    expect(list.removal("ana@example.org")).toBe("removed");
    expect(sent).toEqual([{ with: ["ana@example.org"] }]);
  });

  it("marks a removal that failed, and keeps the row", async () => {
    const list = grantList(
      async () => listed([entry({})]),
      async () => ({ kind: "failed" }),
      true,
    );
    list.start();
    await flush();
    list.ask("ana@example.org");
    list.confirm("ana@example.org");
    await flush();
    expect(list.removal("ana@example.org")).toBe("failed");
  });

  it("keeps the question about removing access when the list is read again", async () => {
    const reads = [deferred<GrantListResult>(), deferred<GrantListResult>()];
    let next = 0;
    const list = grantList(
      () => (reads[next++] as { promise: Promise<GrantListResult> }).promise,
      async () => ({ kind: "revoked" }),
      true,
    );
    list.start();
    reads[0]?.settle(listed([entry({})]));
    await flush();
    list.reload();
    list.ask("ana@example.org");
    expect(list.removal("ana@example.org")).toBe("confirming");
    reads[1]?.settle(listed([entry({})]));
    await flush();
    expect(list.removal("ana@example.org")).toBe("confirming");
  });
});
