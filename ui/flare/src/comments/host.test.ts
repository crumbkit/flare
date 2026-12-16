// The box the comments put around the server's article.
import { expect, it } from "vitest";
import { readingHost } from "./host.ts";

it("keeps the text a reader selected before the script ran when it puts the margin beside the article", () => {
  document.body.innerHTML =
    '<main class="screen"><article class="doc"><p>A new forecast arrives every hour.</p></article><section id="comments" data-flare="f1" data-version="2"></section></main>';
  const text = document.querySelector("p")?.firstChild;
  if (!text) throw new Error("no text");
  document.getSelection()?.setBaseAndExtent(text, 2, text, 14);
  const host = readingHost(document);
  expect(host?.article.parentElement).toHaveClass("with-margin");
  expect(document.getSelection()?.toString()).toBe("new forecast");
});
