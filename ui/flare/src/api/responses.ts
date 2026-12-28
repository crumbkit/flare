// The responses resource: the schemas of the contract's ResponseList and
// ResponseRow (schema/flare-api.schema.json), and the loader that reads one
// page of a flare's responses into the headless list's rows. The loader
// answers a result for every outcome, so the list never sees a thrown error.
import { z } from "@crumbkit/web/zod";
import type { LoadResponses, LoadResult, ResponseRow } from "@flare/headless/responses/list";
import { ApiError, request } from "./client.ts";

const wireFlareRef = z.object({ id: z.string(), title: z.string() });

export const wireResponseRow = z.object({
  id: z.string(),
  title: z.string(),
  format: z.enum(["markdown", "html"]),
  owner: z.string(),
  version: z.number().int().positive(),
  at: z.string(),
  also: z.array(wireFlareRef),
  comments: z.number().int().nonnegative(),
});

export const wireResponseList = z.object({
  flare: z.string(),
  items: z.array(wireResponseRow),
  before: z.string().nullish(),
});

function row(wire: z.infer<typeof wireResponseRow>): ResponseRow {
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
      const wire = await request(`${path}${query}`, wireResponseList);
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
