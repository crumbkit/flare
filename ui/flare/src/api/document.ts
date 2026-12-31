// The page text of one version of a share, which finding a comment's text
// on a later version compares with. `GET /api/shares/<id>/document` answers
// the version's rendered Markdown, the same HTML that the reading page holds
// in its rendered element, and the page text is read from it as the open
// page reads its own.
import { queryOptions } from "@tanstack/react-query";
import { readDocument } from "../comments/pageDom.ts";
import { ApiError, request } from "./client.ts";
import { renderedDocumentSchema } from "./generated/renderedDocumentSchema.ts";

/** The page text of version `version` of share `flare`. */
export function documentTextQuery(flare: string, version: number) {
  return queryOptions({
    queryKey: ["comments", "document-text", flare, version],
    queryFn: async () => {
      const answer = await request(
        `/api/shares/${encodeURIComponent(flare)}/document?version=${encodeURIComponent(String(version))}`,
        renderedDocumentSchema,
      );
      // Only a Markdown version has page text that a comment quotes.
      if (answer.document.format !== "markdown") throw new ApiError("malformed");
      // A document that DOMParser makes runs no script and loads nothing.
      const parsed = new DOMParser().parseFromString(answer.document.html, "text/html");
      return readDocument(parsed.body).text.text;
    },
    // A version's text never changes once published.
    staleTime: Number.POSITIVE_INFINITY,
  });
}
