// The document resource: the schema of the contract's rendered document
// (schema/flare-api.schema.json) and the query of one version of a flare.
import { queryOptions } from "@tanstack/react-query";
import { z } from "zod";
import { request } from "./client.ts";

export const wireDocument = z.object({
  share: z.string(),
  title: z.string(),
  version: z.number().int().positive(),
  latest: z.number().int().positive(),
  cursor: z.string().nullish(),
  document: z.discriminatedUnion("format", [
    z.object({ format: z.literal("markdown"), html: z.string() }),
    z.object({ format: z.literal("html"), frame: z.string() }),
  ]),
});

export type RenderedDocument = z.infer<typeof wireDocument>;

/** Version `version` of `flare`, rendered. */
export function documentQuery(flare: string, version: number) {
  const path = `/api/shares/${encodeURIComponent(flare)}/document?version=${version}`;
  return queryOptions({
    queryKey: ["document", flare, version],
    queryFn: () => request(path, wireDocument),
    // A version's document never changes once published.
    staleTime: Number.POSITIVE_INFINITY,
  });
}
