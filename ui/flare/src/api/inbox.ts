// The Inbox resource: the schemas of the contract's InboxList, InboxRow and
// SeenMarker (schema/flare-api.schema.json), the loader that reads the
// reader's Inbox into the headless Inbox's rows, and the write that stores a
// reading page's seen marker. Both answer a result for every outcome, so
// neither the Inbox nor the reading page sees a thrown error.
import { z } from "@crumbkit/web/zod";
import type { InboxResult, InboxRow } from "@flare/headless/inbox/list";
import { ApiError, request } from "./client.ts";

const wireFlareRef = z.object({ id: z.string(), title: z.string() });

const wireInboxNew = z.discriminatedUnion("kind", [
  z.object({ kind: z.literal("share") }),
  z.object({ kind: z.literal("response") }),
  z.object({ kind: z.literal("comments"), count: z.number().int().nonnegative() }),
  z.object({ kind: z.literal("version") }),
]);

export const wireInboxRow = z.object({
  id: z.string(),
  title: z.string(),
  format: z.enum(["markdown", "html"]),
  owner: z.string(),
  version: z.number().int().positive(),
  team: z.string().optional(),
  new: wireInboxNew.optional(),
  comments: z.number().int().nonnegative(),
  responds_to: z.array(wireFlareRef),
  at: z.string(),
});

export const wireInboxList = z.object({
  items: z.array(wireInboxRow),
  more: z.boolean(),
});

export const wireSeenMarker = z.object({
  cursor: z.string(),
  version: z.number().int().positive(),
});

function row(wire: z.infer<typeof wireInboxRow>): InboxRow {
  return {
    id: wire.id,
    title: wire.title,
    format: wire.format,
    owner: wire.owner,
    version: wire.version,
    ...(wire.team === undefined ? {} : { team: wire.team }),
    ...(wire.new === undefined ? {} : { new: wire.new.kind }),
    newComments: wire.new?.kind === "comments" ? wire.new.count : 0,
    comments: wire.comments,
    respondsTo: wire.responds_to,
    at: wire.at,
  };
}

/** Reads the reader's Inbox. */
export function inboxLoader(): () => Promise<InboxResult> {
  return async () => {
    try {
      const wire = await request("/api/inbox", wireInboxList);
      return { kind: "page", page: { rows: wire.items.map(row), more: wire.more } };
    } catch (error) {
      const signedOut = error instanceof ApiError && error.kind === "signed-out";
      return { kind: "failed", failure: signedOut ? "signed-out" : "no-answer" };
    }
  };
}

/**
 * Stores that the reader's page showed `flare` at `cursor` and `version`,
 * and answers whether the server kept it. A write that fails leaves the
 * flare new in the Inbox until the next open stores it.
 */
export async function markSeen(flare: string, cursor: string, version: number): Promise<boolean> {
  try {
    await request(`/api/seen/${encodeURIComponent(flare)}`, wireSeenMarker, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ cursor, version }),
    });
    return true;
  } catch {
    return false;
  }
}
