import { describe, expect, it, vi } from "vitest";
import { z } from "zod";
import contract from "../../../../schema/flare-api.schema.json" with { type: "json" };
import { inboxLoader, markSeen, wireInboxList, wireInboxRow, wireSeenMarker } from "./inbox.ts";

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
  rows: [
    {
      share: "f1",
      title: "Weather holds for the island ferry",
      format: "markdown",
      by: "ana.okafor@example.com",
      version: 3,
      team: "harbour-ops",
      new: "comments",
      new_comments: 1,
      comments: 4,
      responds_to: [],
      at: "2026-11-22T11:27:00Z",
    },
    {
      share: "f2",
      title: "Review: winter timetable, Sunday gaps",
      format: "html",
      by: "jonas.weber@example.com",
      version: 1,
      new_comments: 0,
      comments: 0,
      responds_to: [{ id: "f9", title: "Winter timetable draft" }],
      at: "2026-11-22T08:40:00Z",
    },
  ],
  more: false,
};

describe("the Inbox schemas", () => {
  it("have the properties and the required fields of the contract's Inbox types", () => {
    const defs = contract.$defs;
    for (const [name, schema] of [
      ["InboxRow", wireInboxRow],
      ["InboxList", wireInboxList],
      ["SeenMarker", wireSeenMarker],
    ] as const) {
      expect(shapeOf(z.toJSONSchema(schema)), name).toEqual(shapeOf(defs[name]));
    }
  });
});

describe("the Inbox loader", () => {
  it("reads the Inbox as the headless Inbox's rows", async () => {
    const fetch = vi.fn(async () => json(200, list));
    vi.stubGlobal("fetch", fetch);
    expect(await inboxLoader()()).toEqual({
      kind: "page",
      page: {
        rows: [
          {
            id: "f1",
            title: "Weather holds for the island ferry",
            format: "markdown",
            owner: "ana.okafor@example.com",
            version: 3,
            team: "harbour-ops",
            new: "comments",
            newComments: 1,
            comments: 4,
            respondsTo: [],
            at: "2026-11-22T11:27:00Z",
          },
          {
            id: "f2",
            title: "Review: winter timetable, Sunday gaps",
            format: "html",
            owner: "jonas.weber@example.com",
            version: 1,
            newComments: 0,
            comments: 0,
            respondsTo: [{ id: "f9", title: "Winter timetable draft" }],
            at: "2026-11-22T08:40:00Z",
          },
        ],
        more: false,
      },
    });
    expect(fetch).toHaveBeenCalledWith("/api/inbox", { credentials: "same-origin" });
  });

  it("an ended session is signed-out, and any other failure has no answer", async () => {
    for (const [answer, failure] of [
      [json(401, {}), "signed-out"],
      [json(503, {}), "no-answer"],
      [json(200, { rows: "x" }), "no-answer"],
    ] as const) {
      vi.stubGlobal(
        "fetch",
        vi.fn(async () => answer),
      );
      expect(await inboxLoader()()).toEqual({ kind: "failed", failure });
    }
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => {
        throw new TypeError("offline");
      }),
    );
    expect(await inboxLoader()()).toEqual({ kind: "failed", failure: "no-answer" });
  });
});

describe("the seen marker", () => {
  it("is stored with a JSON PUT of the cursor and version the page showed", async () => {
    const fetch = vi.fn(async () => json(200, { cursor: "fc1.AAAAAAAAACo", version: 3 }));
    vi.stubGlobal("fetch", fetch);
    expect(await markSeen("f1", "fc1.AAAAAAAAACo", 3)).toBe(true);
    expect(fetch).toHaveBeenCalledWith("/api/seen/f1", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ cursor: "fc1.AAAAAAAAACo", version: 3 }),
      credentials: "same-origin",
    });
  });

  it("a refused or unanswered write answers false and throws nothing", async () => {
    for (const answer of [json(404, {}), json(503, {})]) {
      vi.stubGlobal(
        "fetch",
        vi.fn(async () => answer),
      );
      expect(await markSeen("f1", "fc1.AAAAAAAAACo", 3)).toBe(false);
    }
  });
});
