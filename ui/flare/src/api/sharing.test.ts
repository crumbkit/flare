import { z } from "@crumbkit/web/zod";
import { describe, expect, it, vi } from "vitest";
import contract from "../../../../schema/flare-api.schema.json" with { type: "json" };
import { forgetter, granter, grantsLoader, revoker, suggester } from "./sharing.ts";

function json(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

const problem = (code: string, status: number, recipient?: string) => ({
  type: "about:blank",
  title: "Refused",
  status,
  code,
  detail: "a sentence the dialog does not read",
  ...(recipient === undefined ? {} : { recipient }),
});

describe("the contract's schema of a code", () => {
  const $defs = z.record(z.string(), z.any()).parse(contract.$defs);
  const checker = (name: string) => z.fromJSONSchema({ $ref: `#/$defs/${name}`, $defs });

  it("passes a problem with a known code and one with a code that a newer server added", () => {
    const problems = checker("ProblemDocument");
    for (const code of ["flare::requests::slow_body", "flare::future::kind"]) {
      expect(problems.safeParse(problem(code, 408)).success, code).toBe(true);
    }
    const { code: _, ...none } = problem("", 408);
    expect(problems.safeParse(none).success).toBe(false);
    expect(problems.safeParse({ ...none, code: 408 }).success).toBe(false);
  });

  it("passes an everyone choice with a known refusal, a newer one and an audience", () => {
    const choices = checker("EveryoneChoice");
    for (const code of ["flare::grants::everyone_unbounded", "flare::future::kind"]) {
      expect(choices.safeParse({ kind: "refused", code }).success, code).toBe(true);
    }
    expect(choices.safeParse({ kind: "available", audience: "example.org" }).success).toBe(true);
    expect(choices.safeParse({ kind: "refused", code: 1 }).success).toBe(false);
    expect(choices.safeParse({ kind: "available" }).success).toBe(false);
  });
});

describe("the grant list loader", () => {
  it("reads a flare's grants and the owner's everyone choice", async () => {
    const fetch = vi.fn(async () =>
      json(200, {
        flare: "f1",
        items: [
          {
            grantee: "everyone",
            kind: "everyone",
            role: "reader",
            state: "active",
            granted_by: "alex@example.org",
            created: "2026-11-24T10:00:00Z",
            audience: "example.org",
          },
        ],
        everyone: { kind: "available", audience: "example.org" },
      }),
    );
    vi.stubGlobal("fetch", fetch);
    expect(await grantsLoader("f1")()).toEqual({
      kind: "listed",
      list: {
        items: [
          {
            grantee: "everyone",
            kind: "everyone",
            role: "reader",
            state: "active",
            grantedBy: "alex@example.org",
            created: "2026-11-24T10:00:00Z",
            audience: "example.org",
          },
        ],
        everyone: { available: true, audience: "example.org", refusal: undefined },
      },
    });
    expect(fetch).toHaveBeenCalledWith("/api/grants/f1", { credentials: "same-origin" });
  });

  it("reads a refused everyone choice as unavailable with its code", async () => {
    vi.stubGlobal("fetch", async () =>
      json(200, {
        flare: "f1",
        items: [],
        everyone: { kind: "refused", code: "flare::grants::everyone_unbounded" },
      }),
    );
    expect(await grantsLoader("f1")()).toEqual({
      kind: "listed",
      list: {
        items: [],
        everyone: {
          available: false,
          audience: undefined,
          refusal: "flare::grants::everyone_unbounded",
        },
      },
    });
  });

  it("reads a grant whose audience is null and a list whose everyone choice is null", async () => {
    vi.stubGlobal("fetch", async () =>
      json(200, {
        flare: "f1",
        items: [
          {
            grantee: "ana@example.org",
            kind: "person",
            role: "reader",
            state: "active",
            granted_by: "alex@example.org",
            created: "2026-11-24T10:00:00Z",
            audience: null,
          },
        ],
        everyone: null,
      }),
    );
    expect(await grantsLoader("f1")()).toEqual({
      kind: "listed",
      list: {
        items: [
          {
            grantee: "ana@example.org",
            kind: "person",
            role: "reader",
            state: "active",
            grantedBy: "alex@example.org",
            created: "2026-11-24T10:00:00Z",
          },
        ],
      },
    });
  });

  it("answers failed for every failure", async () => {
    vi.stubGlobal("fetch", async () => json(503, {}));
    expect(await grantsLoader("f1")()).toEqual({ kind: "failed" });
  });
});

describe("the granter", () => {
  it("posts the picks, everyone among them, as JSON from this origin", async () => {
    const fetch = vi.fn(async () => json(200, { share: "f1" }));
    vi.stubGlobal("fetch", fetch);
    expect(await granter("f1")({ with: ["ana@example.org", "everyone"] })).toEqual({
      kind: "granted",
    });
    expect(fetch).toHaveBeenCalledWith("/api/grants/f1", {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ with: ["ana@example.org", "everyone"] }),
    });
  });

  it("keeps a refusal's code and the recipient it refused", async () => {
    vi.stubGlobal("fetch", async () =>
      json(404, problem("flare::teams::not_found", 404, "team:desgin")),
    );
    expect(await granter("f1")({ with: ["team:design", "team:desgin"] })).toEqual({
      kind: "refused",
      code: "flare::teams::not_found",
      recipient: "team:desgin",
    });
    vi.stubGlobal("fetch", async () => json(409, problem("flare::grants::too_many", 409)));
    expect(await granter("f1")({ with: ["ana@example.org"] })).toEqual({
      kind: "refused",
      code: "flare::grants::too_many",
    });
  });

  it("keeps a refusal's code when the recipient it names is null", async () => {
    vi.stubGlobal("fetch", async () =>
      json(409, { ...problem("flare::grants::too_many", 409), recipient: null }),
    );
    expect(await granter("f1")({ with: ["ana@example.org"] })).toEqual({
      kind: "refused",
      code: "flare::grants::too_many",
    });
  });

  it("keeps a refusal's code when the problem document carries no title or status", async () => {
    vi.stubGlobal("fetch", async () => json(403, { code: "flare::shares::forbidden" }));
    expect(await granter("f1")({ with: ["ana@example.org"] })).toEqual({
      kind: "refused",
      code: "flare::shares::forbidden",
    });
  });

  it("has no answer when the request fails or the answer is not a problem document", async () => {
    vi.stubGlobal("fetch", async () => {
      throw new TypeError("offline");
    });
    expect(await granter("f1")({ with: ["a"] })).toEqual({ kind: "no-answer" });
    vi.stubGlobal("fetch", async () => new Response("bad gateway", { status: 502 }));
    expect(await granter("f1")({ with: ["a"] })).toEqual({ kind: "no-answer" });
  });
});

describe("the revoker", () => {
  it("deletes one grant and answers whether Flare did", async () => {
    const fetch = vi.fn(async () => json(200, { flare: "f1", revoked: ["ana@example.org"] }));
    vi.stubGlobal("fetch", fetch);
    expect(await revoker("f1")({ with: ["ana@example.org"] })).toEqual({
      kind: "revoked",
    });
    expect(fetch).toHaveBeenCalledWith("/api/grants/f1", {
      method: "DELETE",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ with: ["ana@example.org"] }),
    });
    vi.stubGlobal("fetch", async () => json(503, {}));
    expect(await revoker("f1")({ with: ["a"] })).toEqual({ kind: "failed" });
  });
});

describe("the suggester", () => {
  it("reads the matching past recipients and the caller's teams", async () => {
    const fetch = vi.fn(async (path: string) =>
      path.startsWith("/api/recipients")
        ? json(200, {
            items: [{ person: "ana@example.org", last_shared: "2026-12-10T09:00:00Z", shares: 7 }],
          })
        : json(200, {
            items: [
              {
                name: "planning",
                role: "member",
                members: 12,
                managed_by: "flare",
                owner: "mei@example.org",
                created: "2026-11-02T09:00:00Z",
              },
            ],
          }),
    );
    vi.stubGlobal("fetch", fetch);
    expect(await suggester()("an")).toEqual({
      recipients: [{ person: "ana@example.org", lastShared: "2026-12-10T09:00:00Z", shares: 7 }],
      teams: [{ name: "planning", members: 12, role: "member" }],
    });
    expect(fetch).toHaveBeenCalledWith("/api/recipients?q=an&limit=8", {
      credentials: "same-origin",
    });
  });

  it("reads a team that flare keeps and one that the directory keeps", async () => {
    vi.stubGlobal("fetch", async (path: string) =>
      path.startsWith("/api/recipients")
        ? json(200, { items: [] })
        : json(200, {
            items: [
              {
                name: "planning",
                role: "owner",
                members: 3,
                managed_by: "flare",
                owner: "ana@example.org",
                created: "2026-12-01T09:00:00Z",
              },
              { name: "staff", role: "member", members: 40, managed_by: "directory" },
            ],
          }),
    );
    expect(await suggester()("an")).toEqual({
      recipients: [],
      teams: [
        { name: "planning", members: 3, role: "owner" },
        { name: "staff", members: 40, role: "member" },
      ],
    });
  });

  it("reads the teams once for every query", async () => {
    const fetch = vi.fn(async (_path: string) => json(200, { items: [] }));
    vi.stubGlobal("fetch", fetch);
    const suggest = suggester();
    await suggest("a");
    await suggest("an");
    const teams = fetch.mock.calls.filter(([path]) => path === "/api/teams");
    expect(teams).toHaveLength(1);
  });

  it("answers nothing when neither read has an answer", async () => {
    vi.stubGlobal("fetch", async () => json(503, {}));
    expect(await suggester()("an")).toBeUndefined();
  });
});

describe("the forgetter", () => {
  it("deletes one past recipient by its percent-encoded identifier", async () => {
    const fetch = vi.fn(async () => json(200, { person: "ana@example.org", forgotten: true }));
    vi.stubGlobal("fetch", fetch);
    expect(await forgetter()("ana@example.org")).toBe(true);
    expect(fetch).toHaveBeenCalledWith("/api/recipients/ana%40example.org", {
      method: "DELETE",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
    });
  });
});
