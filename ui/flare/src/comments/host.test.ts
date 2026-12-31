// The box the comments put around the server's article.
import { expect, it } from "vitest";
import { readingHost } from "./host.ts";

it("keeps the text a reader selected before the script ran when it puts the margin beside the article", () => {
  document.body.innerHTML =
    '<main class="screen"><article class="doc"><h1>Sailings</h1><div class="rendered"><p>A new forecast arrives every hour.</p></div></article><section id="comments" data-flare="f1" data-version="2"></section></main>';
  const text = document.querySelector("p")?.firstChild;
  if (!text) throw new Error("no text");
  document.getSelection()?.setBaseAndExtent(text, 2, text, 14);
  const host = readingHost(document);
  expect(host?.article.parentElement).toHaveClass("with-margin");
  expect(document.getSelection()?.toString()).toBe("new forecast");
});

it("hands the comments the rendered element, which holds the Markdown and not the page's title", () => {
  document.body.innerHTML =
    '<main class="screen"><article class="doc"><h1>Sailings</h1><div class="rendered"><p>A new forecast arrives every hour.</p></div></article><section id="comments" data-flare="f1" data-version="2"></section></main>';
  const host = readingHost(document);
  expect(host?.rendered).toBe(document.querySelector("article.doc > div.rendered"));
  expect(host?.rendered.textContent).toBe("A new forecast arrives every hour.");
});

it("gives an uploaded HTML share's page an empty rendered element outside the page", () => {
  document.body.innerHTML =
    '<main class="screen"><article class="doc"><h1>Plan</h1><iframe title="Plan"></iframe></article><section id="comments" data-flare="f1" data-version="1"></section></main>';
  const host = readingHost(document);
  expect(host?.article).toBe(document.querySelector("article.doc"));
  expect(host?.rendered.isConnected).toBe(false);
  expect(host?.rendered.childNodes).toHaveLength(0);
});
