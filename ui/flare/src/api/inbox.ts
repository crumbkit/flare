// The Inbox resource: the loader that reads the reader's Inbox into the
// headless Inbox's rows, and the write that stores a reading page's seen
// marker. Both read the contract's InboxList and SeenMarker through the
// schemas that kubb generates from schema/flare-api.schema.json, and both
// answer a result for every outcome, so neither the Inbox nor the reading
// page sees a thrown error.
import type { z } from "@crumbkit/web/zod";
import type { InboxResult, InboxRow } from "@flare/headless/inbox/list";
import { ApiError, request } from "./client.ts";
import { inboxListSchema } from "./generated/inboxListSchema.ts";
import type { inboxRowSchema } from "./generated/inboxRowSchema.ts";
import { seenMarkerSchema } from "./generated/seenMarkerSchema.ts";

function row(wire: z.infer<typeof inboxRowSchema>): InboxRow {
  return {
    id: wire.id,
    title: wire.title,
    format: wire.format,
    owner: wire.owner,
    version: wire.version,
    ...(wire.team == null ? {} : { team: wire.team }),
    ...(wire.new == null ? {} : { new: wire.new.kind }),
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
      const wire = await request("/api/inbox", inboxListSchema);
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
    await request(`/api/seen/${encodeURIComponent(flare)}`, seenMarkerSchema, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ cursor, version }),
    });
    return true;
  } catch {
    return false;
  }
}
