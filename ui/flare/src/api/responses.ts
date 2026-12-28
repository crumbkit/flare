// The responses resource: the loader that reads one page of a flare's
// responses into the headless list's rows, through the schema of the
// contract's ResponseList that kubb generates from
// schema/flare-api.schema.json. The loader answers a result for every
// outcome, so the list never sees a thrown error.
import type { z } from "@crumbkit/web/zod";
import type { LoadResponses, LoadResult, ResponseRow } from "@flare/headless/responses/list";
import { ApiError, request } from "./client.ts";
import { responseListSchema } from "./generated/responseListSchema.ts";
import type { responseRowSchema } from "./generated/responseRowSchema.ts";

function row(wire: z.infer<typeof responseRowSchema>): ResponseRow {
  return {
    id: wire.id,
    title: wire.title,
    format: wire.format,
    owner: wire.owner,
    version: wire.version,
    at: wire.at,
    also: wire.also,
    comments: wire.comments,
  };
}

/** The failure a refused, ended or unanswered read is to the list. */
function failed(error: unknown): LoadResult {
  if (error instanceof ApiError && error.kind === "refused") {
    return { kind: "failed", failure: "gone" };
  }
  if (error instanceof ApiError && error.kind === "signed-out") {
    return { kind: "failed", failure: "signed-out" };
  }
  return { kind: "failed", failure: "no-answer" };
}

/** Reads the responses to `flare` a page at a time. */
export function responsesLoader(flare: string): LoadResponses {
  const path = `/api/shares/${encodeURIComponent(flare)}/responses`;
  return async (before) => {
    const query = before === undefined ? "" : `?before=${encodeURIComponent(before)}`;
    try {
      const wire = await request(`${path}${query}`, responseListSchema);
      const rows = wire.items.map(row);
      return {
        kind: "page",
        page: wire.before == null ? { rows } : { rows, before: wire.before },
      };
    } catch (error) {
      return failed(error);
    }
  };
}
