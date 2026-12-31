// The page text of one reading page and the anchors that selecting on it
// makes, recorded in tests/fixtures/document/recorded-anchors.json. A stored
// comment holds such an anchor, so a page that reads other text would move
// the comment.
import { readFileSync, writeFileSync } from "node:fs";
import { selectAnchor } from "@flare/headless/comments/anchor";
import { expect, it } from "vitest";
import { readPage } from "./pageDom.ts";

const fixtures = "tests/fixtures/document";
const quotes = [
  "Sailings",
  "Read this before the crossing season starts.",
  "gust limit in knots",
  "gust_limit_knots",
  "If its peak gust for the crossing is above the limit, the sailing is held",
  "When a sailing is held",
  "sees the forecast and the limit",
  "peak > limit",
  "more than 5 knots above the limit cancels the sailing at once",
  "with no review.",
];

function read() {
  const html = readFileSync(`${fixtures}/recorded-page.html`, "utf8");
  const article = new DOMParser()
    .parseFromString(html, "text/html")
    .querySelector("article.doc");
  if (article === null) throw new Error("the page has no article");
  const page = readPage(article);
  const anchors = quotes.map((quote) => {
    const at = page.text.text.indexOf(quote);
    const from = page.text.places[at];
    // A selection ends just after the quote's last character, in that
    // character's own piece.
    const last = page.text.places[at + quote.length - 1];
    const to = last && { ...last, offset: last.offset + 1 };
    if (at < 0 || from === undefined || to === undefined) throw new Error(`no ${quote}`);
    const made = selectAnchor(page.text, page.pieces, from, to, 2);
    if (made.outcome !== "anchor") throw new Error(`${quote}: ${made.outcome}`);
    return { anchor: made.anchor, start: made.start, end: made.end };
  });
  return { text: page.text.text, anchors };
}

it("reads the recorded page text and makes the recorded anchors", () => {
  const made = read();
  if (process.env.FLARE_RECORD) {
    writeFileSync(`${fixtures}/recorded-anchors.json`, `${JSON.stringify(made, null, 2)}\n`);
  }
  expect(made).toEqual(JSON.parse(readFileSync(`${fixtures}/recorded-anchors.json`, "utf8")));
});
