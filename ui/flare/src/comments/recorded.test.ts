// recorded-anchors.json holds the page text of a reading page that an
// earlier flare served for tests/fixtures/document/version-2.md, and the
// anchors that selecting on that page made. Stored comments hold such
// anchors. The document that flare serves now must give the same text, so
// that each stored comment stays at its place. version-2.json is the
// server's answer for that version, which a server test keeps equal to
// what the server answers.
import { readFileSync } from "node:fs";
import { z } from "@crumbkit/web/zod";
import { locate, selectAnchor } from "@flare/headless/comments/anchor";
import { describe, expect, it } from "vitest";
import { renderedDocumentSchema } from "../api/generated/renderedDocumentSchema.ts";
import { readDocument } from "./pageDom.ts";

const fixtures = "tests/fixtures/document";
const anchor = z.object({
  quote: z.string(),
  prefix: z.string(),
  suffix: z.string(),
  version: z.number(),
});
const recorded = z
  .object({
    text: z.string(),
    anchors: z.array(z.object({ anchor, start: z.number(), end: z.number() })).min(1),
  })
  .parse(JSON.parse(readFileSync(`${fixtures}/recorded-anchors.json`, "utf8")));

/** The rendered element of version 2 as the document route answers it. */
function rendered(): HTMLElement {
  const answer = renderedDocumentSchema.parse(
    JSON.parse(readFileSync(`${fixtures}/version-2.json`, "utf8")),
  );
  if (answer.document.format !== "markdown") throw new Error("version 2 is Markdown");
  const element = document.createElement("div");
  element.innerHTML = answer.document.html;
  return element;
}

describe("the recorded comment anchors", () => {
  it("have the page text of the document that the server answers now", () => {
    expect(readDocument(rendered()).text.text).toBe(recorded.text);
  });

  it.each(recorded.anchors)("are found at their place: $anchor.quote", ({ anchor, start, end }) => {
    const text = readDocument(rendered()).text.text;
    expect(locate(anchor, text, 2)).toEqual({ state: "anchored", start, end });
  });

  it.each(recorded.anchors)("are the anchors a selection makes now: $anchor.quote", (made) => {
    const page = readDocument(rendered());
    const from = page.text.places[made.start];
    // A selection ends just after the quote's last character, in that
    // character's own piece.
    const last = page.text.places[made.end - 1];
    const to = last && { ...last, offset: last.offset + 1 };
    if (from === undefined || to === undefined) throw new Error("the place is not in the text");
    expect(selectAnchor(page.text, page.pieces, from, to, 2)).toEqual({
      outcome: "anchor",
      ...made,
    });
  });
});
