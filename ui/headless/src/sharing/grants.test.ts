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
});

/**
 * A grant list whose reads and removals the test settles by hand. Each call
 * of `load` takes the next read; each call of `revoke` takes the next gate.
 */
function heldList() {
  const reads: ReturnType<typeof deferred<GrantListResult>>[] = [];
  const revokes: ReturnType<typeof deferred<RevokeResult>>[] = [];
  const list = grantList(
    () => {
      const read = deferred<GrantListResult>();
      reads.push(read);
      return read.promise;
    },
    () => {
      const gate = deferred<RevokeResult>();
      revokes.push(gate);
      return gate.promise;
    },
    true,
  );
  /** Settles read `index` and waits for the list to take it. */
  const answer = async (index: number, result: GrantListResult) => {
    reads[index]?.settle(result);
    await flush();
  };
  /** Settles removal `index` and waits for the list to take it. */
  const finish = async (index: number, result: RevokeResult) => {
    revokes[index]?.settle(result);
    await flush();
  };
  const keys = () => {
    const state = list.getSnapshot();
    return state.state === "listed" ? state.rows.map((row) => row.key) : [];
  };
  return { list, answer, finish, keys };
}

const ana = entry({});
const ben = entry({ grantee: "ben@example.org" });
const cat = entry({ grantee: "cat@example.org" });

describe("grantList when the list is read again", () => {
  it("keeps the question about removing access when the list is read again", async () => {
    const { list, answer } = heldList();
    list.start();
    await answer(0, listed([ana]));
    list.reload();
    list.ask("ana@example.org");
    expect(list.removal("ana@example.org")).toBe("confirming");
    await answer(1, listed([ana]));
    expect(list.removal("ana@example.org")).toBe("confirming");
  });

  it("keeps a removal under way when the list is read again, and marks it removed once it ends", async () => {
    const { list, answer, finish } = heldList();
    list.start();
    await answer(0, listed([ana]));
    list.ask("ana@example.org");
    list.confirm("ana@example.org");
    list.reload();
    await answer(1, listed([ana]));
    expect(list.removal("ana@example.org")).toBe("removing");
    await finish(0, { kind: "revoked" });
    expect(list.removal("ana@example.org")).toBe("removed");
  });

  it("keeps a removal that failed when the list is read again", async () => {
    const { list, answer, finish } = heldList();
    list.start();
    await answer(0, listed([ana]));
    list.ask("ana@example.org");
    list.confirm("ana@example.org");
    await finish(0, { kind: "failed" });
    list.reload();
    await answer(1, listed([ana]));
    expect(list.removal("ana@example.org")).toBe("failed");
  });

  it("keeps a row removed when its removal ends during a read whose list still holds it", async () => {
    const { list, answer, finish } = heldList();
    list.start();
    await answer(0, listed([ana]));
    list.ask("ana@example.org");
    list.confirm("ana@example.org");
    list.reload();
    await finish(0, { kind: "revoked" });
    await answer(1, listed([ana]));
    expect(list.removal("ana@example.org")).toBe("removed");
  });

  it("shows a person removed and then shared with again as an ordinary row", async () => {
    const { list, answer, finish } = heldList();
    list.start();
    await answer(0, listed([ana]));
    list.ask("ana@example.org");
    list.confirm("ana@example.org");
    await finish(0, { kind: "revoked" });
    list.reload();
    await answer(1, listed([ana]));
    expect(list.removal("ana@example.org")).toBe("idle");
    list.ask("ana@example.org");
    expect(list.removal("ana@example.org")).toBe("confirming");
  });

  it("keeps the list of the later read when an earlier read ends after it", async () => {
    const { list, answer, keys } = heldList();
    list.start();
    await answer(0, listed([ana]));
    list.reload();
    list.reload();
    await answer(2, listed([ana, ben]));
    await answer(1, listed([ana]));
    expect(keys()).toEqual(["ana@example.org", "ben@example.org"]);
  });

  it("keeps the list of the later read when an earlier read fails after it", async () => {
    const { list, answer, keys } = heldList();
    list.start();
    await answer(0, listed([ana]));
    list.reload();
    list.reload();
    await answer(2, listed([ana, ben]));
    await answer(1, { kind: "failed" });
    expect(list.getSnapshot().state).toBe("listed");
    expect(keys()).toEqual(["ana@example.org", "ben@example.org"]);
  });

  it("keeps in their places the rows being removed when a read no longer lists them, until a later read", async () => {
    const { list, answer, finish, keys } = heldList();
    list.start();
    await answer(0, listed([ana, ben, cat]));
    list.ask("ana@example.org");
    list.confirm("ana@example.org");
    list.ask("ben@example.org");
    list.confirm("ben@example.org");
    list.reload();
    await finish(1, { kind: "revoked" });
    await answer(1, listed([cat]));
    expect(keys()).toEqual(["ana@example.org", "ben@example.org", "cat@example.org"]);
    expect(list.removal("ana@example.org")).toBe("removing");
    expect(list.removal("ben@example.org")).toBe("removed");
    await finish(0, { kind: "revoked" });
    expect(list.removal("ana@example.org")).toBe("removed");
    list.reload();
    await answer(2, listed([cat]));
    expect(keys()).toEqual(["cat@example.org"]);
  });

  it("keeps a row being removed in its place between the rows a read still lists", async () => {
    const { list, answer, keys } = heldList();
    list.start();
    await answer(0, listed([ana, ben, cat]));
    list.ask("ben@example.org");
    list.confirm("ben@example.org");
    list.reload();
    await answer(1, listed([ana, cat]));
    expect(keys()).toEqual(["ana@example.org", "ben@example.org", "cat@example.org"]);
  });

  it("marks a row removed when its removal ends after a read failed and a later read still lists it", async () => {
    const { list, answer, finish } = heldList();
    list.start();
    await answer(0, listed([ana]));
    list.ask("ana@example.org");
    list.confirm("ana@example.org");
    list.reload();
    await answer(1, { kind: "failed" });
    list.retry();
    await finish(0, { kind: "revoked" });
    await answer(2, listed([ana]));
    expect(list.removal("ana@example.org")).toBe("removed");
  });

  it("marks a row removed when its removal ends after an earlier read failed and the later read still lists it", async () => {
    const { list, answer, finish } = heldList();
    list.start();
    await answer(0, listed([ana]));
    list.ask("ana@example.org");
    list.confirm("ana@example.org");
    list.reload();
    list.reload();
    await answer(1, { kind: "failed" });
    await finish(0, { kind: "revoked" });
    await answer(2, listed([ana]));
    expect(list.removal("ana@example.org")).toBe("removed");
  });

  it("drops a row that a read no longer lists when nothing is removing it", async () => {
    const { list, answer, keys } = heldList();
    list.start();
    await answer(0, listed([ana, ben]));
    list.ask("ana@example.org");
    list.reload();
    await answer(1, listed([ben]));
    expect(keys()).toEqual(["ben@example.org"]);
    expect(list.removal("ana@example.org")).toBe("idle");
  });
});
