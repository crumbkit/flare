import { describe, expect, it, vi } from "vitest";
import { z } from "zod";
import contract from "../../../../schema/flare-api.schema.json" with { type: "json" };
import {
  forgetter,
  granter,
  grantsLoader,
  revoker,
  suggester,
  wireEveryoneChoice,
  wireGrantEntry,
  wireGrantList,
  wireRecipientEntry,
  wireRecipientForgotten,
  wireRecipientList,
} from "./sharing.ts";

/** The property names and the required names of one contract type. */
function shapeOf(schema: unknown): { properties: string[]; required: string[] } {
  const parsed = z
    .object({ properties: z.record(z.string(), z.unknown()), required: z.array(z.string()) })
    .parse(schema);
  return {
    properties: Object.keys(parsed.properties).sort(),
    required: [...parsed.required].sort(),
  };
}

function json(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

const problem = (code: string, status: number, detail?: string) => ({
  type: "about:blank",
  title: "Refused",
  status,
  code,
  ...(detail === undefined ? {} : { detail }),
});

describe("the sharing schemas", () => {
  it("have the properties and the required fields of the contract's types", () => {
    const defs = contract.$defs;
    for (const [name, schema] of [
      ["GrantList", wireGrantList],
      ["GrantEntry", wireGrantEntry],
      ["EveryoneChoice", wireEveryoneChoice],
      ["RecipientList", wireRecipientList],
      ["RecipientEntry", wireRecipientEntry],
      ["RecipientForgotten", wireRecipientForgotten],
    ] as const) {
      expect(shapeOf(z.toJSONSchema(schema)), name).toEqual(shapeOf(defs[name]));
    }
  });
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

  it("passes an everyone choice with a known refusal, a newer one and none", () => {
    const choices = checker("EveryoneChoice");
    for (const refusal of ["flare::grants::everyone_unbounded", "flare::future::kind", null]) {
      const choice = { available: refusal === null, audience: null, refusal };
      expect(choices.safeParse(choice).success, `${refusal}`).toBe(true);
    }
    expect(choices.safeParse({ available: false, refusal: 1 }).success).toBe(false);
  });
});

describe("the grant list loader", () => {
  it("reads a flare's grants and the owner's everyone choice", async () => {
    const fetch = vi.fn(async () =>
      json(200, {
        share: "f1",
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
        everyone: { available: true, audience: "example.org", refusal: null },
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

  it("answers failed for every failure", async () => {
    vi.stubGlobal("fetch", async () => json(503, {}));
    expect(await grantsLoader("f1")()).toEqual({ kind: "failed" });
  });
});

describe("the granter", () => {
  it("posts the picks and everyone as JSON from this origin", async () => {
    const fetch = vi.fn(async () => json(200, { share: "f1" }));
    vi.stubGlobal("fetch", fetch);
    expect(await granter("f1")({ with: ["ana@example.org"], everyone: true })).toEqual({
      kind: "granted",
    });
    expect(fetch).toHaveBeenCalledWith("/api/grants/f1", {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ with: ["ana@example.org"], everyone: true }),
    });
  });

  it("keeps a refusal's code and detail", async () => {
    vi.stubGlobal("fetch", async () =>
      json(400, problem("flare::recipients::not_an_address", 400, "an is not an email address")),
    );
    expect(await granter("f1")({ with: ["an"], everyone: false })).toEqual({
      kind: "refused",
      code: "flare::recipients::not_an_address",
      detail: "an is not an email address",
    });
  });

  it("has no answer when the request fails or the answer is not a problem document", async () => {
    vi.stubGlobal("fetch", async () => {
      throw new TypeError("offline");
    });
    expect(await granter("f1")({ with: ["a"], everyone: false })).toEqual({ kind: "no-answer" });
    vi.stubGlobal("fetch", async () => new Response("bad gateway", { status: 502 }));
    expect(await granter("f1")({ with: ["a"], everyone: false })).toEqual({ kind: "no-answer" });
  });
});

describe("the revoker", () => {
  it("deletes one grant and answers whether Flare did", async () => {
    const fetch = vi.fn(async () => json(200, { share: "f1", revoked: ["ana@example.org"] }));
    vi.stubGlobal("fetch", fetch);
    expect(await revoker("f1")({ with: ["ana@example.org"], everyone: false })).toEqual({
      kind: "revoked",
    });
    expect(fetch).toHaveBeenCalledWith("/api/grants/f1", {
      method: "DELETE",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ with: ["ana@example.org"], everyone: false }),
    });
    vi.stubGlobal("fetch", async () => json(503, {}));
    expect(await revoker("f1")({ with: ["a"], everyone: false })).toEqual({ kind: "failed" });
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
            items: [{ name: "planning", role: "member", members: 12, managed_by: "flare" }],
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
