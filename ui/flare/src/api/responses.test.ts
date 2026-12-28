import { z } from "@crumbkit/web/zod";
import { describe, expect, it, vi } from "vitest";
import contract from "../../../../schema/flare-api.schema.json" with { type: "json" };
import { responsesLoader, wireResponseList, wireResponseRow } from "./responses.ts";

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

const list = {
  flare: "f1",
  items: [
    {
      id: "r1",
      title: "Counter-proposal: hold by wave height as well as gust",
      format: "markdown",
      owner: "mei.tanaka@example.com",
      version: 2,
      at: "2026-11-20T14:48:00Z",
      also: [{ id: "f2", title: "Winter timetable draft" }],
      comments: 5,
    },
  ],
  before: "fr1.next",
};

describe("the responses schemas", () => {
  it("have the properties and the required fields of the contract's response types", () => {
    const defs = contract.$defs;
    for (const [name, schema] of [
      ["ResponseRow", wireResponseRow],
      ["ResponseList", wireResponseList],
    ] as const) {
      expect(shapeOf(z.toJSONSchema(schema)), name).toEqual(shapeOf(defs[name]));
    }
  });
});

describe("the responses loader", () => {
  it("reads the newest page, then the page below a cursor, as the headless list's rows", async () => {
    const fetch = vi.fn(async () => json(200, list));
    vi.stubGlobal("fetch", fetch);
    const load = responsesLoader("f1");
    expect(await load(undefined)).toEqual({
      kind: "page",
      page: {
        rows: [
          {
            id: "r1",
            title: "Counter-proposal: hold by wave height as well as gust",
            format: "markdown",
            owner: "mei.tanaka@example.com",
            version: 2,
            at: "2026-11-20T14:48:00Z",
            also: [{ id: "f2", title: "Winter timetable draft" }],
            comments: 5,
          },
        ],
        before: "fr1.next",
      },
    });
    expect(fetch).toHaveBeenLastCalledWith(
      "/api/shares/f1/responses",
      expect.objectContaining({ credentials: "same-origin" }),
    );
    await load("fr1.next");
    expect(fetch).toHaveBeenLastCalledWith(
      "/api/shares/f1/responses?before=fr1.next",
      expect.anything(),
    );
  });

  it("turns a refusal into gone, an ended session into signed out and the rest into no answer", async () => {
    for (const [status, failure] of [
      [404, "gone"],
      [403, "gone"],
      [401, "signed-out"],
      [503, "no-answer"],
      [400, "no-answer"],
    ] as const) {
      vi.stubGlobal(
        "fetch",
        vi.fn(async () => json(status, { code: "x" })),
      );
      expect(await responsesLoader("f1")(undefined), String(status)).toEqual({
        kind: "failed",
        failure,
      });
    }
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => {
        throw new TypeError("offline");
      }),
    );
    expect(await responsesLoader("f1")(undefined)).toEqual({
      kind: "failed",
      failure: "no-answer",
    });
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => json(200, { flare: "f1" })),
    );
    expect(await responsesLoader("f1")(undefined)).toEqual({
      kind: "failed",
      failure: "no-answer",
    });
  });
});
