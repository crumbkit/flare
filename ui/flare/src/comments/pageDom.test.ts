// The rendered Markdown's text as the headless core reads it, from the
// element the server writes it in.
import { describe, expect, it } from "vitest";
import { clearMarks, keepSelection, markRange, pointAt, readDocument } from "./pageDom.ts";

/** The rendered element of a reading page whose Markdown renders to `body`. */
function article(body: string): HTMLElement {
  document.body.innerHTML = `<main class="screen"><article class="doc"><div class="share-meta"><div class="line">Shared by <b>Ana</b> · version 3</div></div><h1>Sailings</h1>\n<div class="rendered">${body}</div>\n</article></main>`;
  const found = document.querySelector<HTMLElement>("article.doc > div.rendered");
  if (found === null) throw new Error("no rendered element");
  return found;
}

describe("reading the page", () => {
  it("reads the Markdown's text in order and leaves out code chrome", () => {
    const doc = article(
      '<h2>When a sailing is held</h2>\n<p>Each vessel has a <strong>gust</strong> limit.</p>\n<div class="code"><div class="code-head"><span>rust</span><button>Copy</button></div><pre><code>let x = 1;</code></pre></div>',
    );
    expect(readDocument(doc).text.text).toBe(
      "When a sailing is held Each vessel has a gust limit. let x = 1;",
    );
  });

  it("reads none of the page's own banner, line and title, which sit outside the rendered element", () => {
    const doc = article("<p>Each vessel has a gust limit.</p>");
    doc.parentElement?.insertAdjacentHTML(
      "afterbegin",
      '\n<div class="older" role="note"><span>You are reading version 1. The latest is version 2.</span><span class="row"><a href="/s/f1">Read the latest</a><a href="/s/f1/compare?from=1&amp;to=2">Compare with the latest</a></span></div>\n',
    );
    expect(readDocument(doc).text.text).toBe("Each vessel has a gust limit.");
  });

  it("reads a heading that starts the Markdown", () => {
    const doc = article("<h1>Sailings</h1>\n<p>Each vessel has a gust limit.</p>");
    expect(readDocument(doc).text.text).toBe("Sailings Each vessel has a gust limit.");
  });

  it("gives text in a table cell or a diagram the kind a comment may not quote", () => {
    const doc = article(
      '<table><tbody><tr><td>Curlew</td></tr></tbody></table><figure class="dg"><svg><text>Gust</text></svg></figure><p>Prose</p>',
    );
    const { pieces } = readDocument(doc);
    expect(pieces.map((piece) => [piece.text, piece.kind])).toEqual([
      ["Curlew", "other"],
      ["Prose", "prose"],
    ]);
  });

  it("puts the pieces of one paragraph in one block and a list item in a block of its own", () => {
    const doc = article("<p>One <em>two</em></p><ul><li>three</li></ul>");
    const blocks = readDocument(doc).pieces.map((piece) => piece.block);
    expect(blocks[0]).toBe(blocks[1]);
    expect(blocks[2]).not.toBe(blocks[1]);
  });

  it("turns a selection's boundary into a place in the pieces, also when it names an element", () => {
    const doc = article("<p>One <em>two</em> three</p>");
    const page = readDocument(doc);
    const em = doc.querySelector("em");
    const text = em?.firstChild;
    if (!(text instanceof Text) || em === null) throw new Error("no text");
    expect(pointAt(page, text, 1)).toEqual({ piece: 1, offset: 1 });
    expect(pointAt(page, em.parentElement ?? doc, 2)).toEqual({ piece: 2, offset: 0 });
  });
});

describe("marking text", () => {
  it("wraps a range across nodes in marks and clearing restores the text", () => {
    const doc = article("<p>If its peak <strong>gust</strong> is above the limit</p>");
    const page = readDocument(doc);
    const start = page.text.text.indexOf("peak");
    const end = page.text.text.indexOf("above") + "above".length;
    markRange(page, start, end, "anchor");
    const marks = [...doc.querySelectorAll("mark.anchor")].map((mark) => mark.textContent);
    expect(marks).toEqual(["peak ", "gust", " is above"]);
    expect(readDocument(doc).text.text).toBe(page.text.text);
    clearMarks(doc);
    expect(doc.querySelectorAll("mark")).toHaveLength(0);
    expect(doc.querySelector("p")?.innerHTML).toBe(
      "If its peak <strong>gust</strong> is above the limit",
    );
  });
});

describe("keeping the reader's selection while the page's nodes change", () => {
  const paragraph = "<p>If its peak <strong>gust</strong> is above the limit</p><p>Next</p>";
  function nodes(doc: Element) {
    const [first, second] = doc.querySelectorAll("p");
    const start = first?.firstChild;
    const end = first?.lastChild;
    const next = second?.firstChild;
    if (!start || !end || !next) throw new Error("no text");
    return { start, end, next };
  }
  function selection(): Selection {
    const found = document.getSelection();
    if (found === null) throw new Error("no selection");
    return found;
  }
  const mark = (doc: Element) => {
    const page = readDocument(doc);
    const at = page.text.text.indexOf("peak");
    markRange(page, at, page.text.text.indexOf(" the limit"), "anchor");
  };

  it("keeps the selected text and its direction while marks are made and cleared", () => {
    const doc = article(paragraph);
    const { start, end } = nodes(doc);
    // Dragged from the end back to the start, so the focus comes first.
    selection().setBaseAndExtent(end, " is above".length, start, "If its ".length);
    for (const change of [() => mark(doc), () => clearMarks(doc)]) {
      keepSelection(doc, change);
      const now = selection();
      expect(now.toString()).toBe("peak gust is above");
      const { anchorNode, anchorOffset, focusNode, focusOffset } = now;
      if (anchorNode === null || focusNode === null) throw new Error("nothing is selected");
      const anchor = document.createRange();
      anchor.setStart(anchorNode, anchorOffset);
      expect(anchor.comparePoint(focusNode, focusOffset)).toBe(-1);
    }
  });

  it("keeps the end of a selection that runs past the article", () => {
    const doc = article(paragraph);
    const after = document.createElement("p");
    after.textContent = "After the article";
    doc.after(after);
    const { start } = nodes(doc);
    selection().setBaseAndExtent(start, "If its ".length, after.firstChild ?? after, 5);
    const before = selection().toString();
    keepSelection(doc, () => mark(doc));
    expect(selection().toString()).toBe(before);
  });

  it("leaves a selection outside the article and an empty selection alone", () => {
    const doc = article(paragraph);
    const name = document.createElement("p");
    name.textContent = "Outside";
    doc.after(name);
    selection().setBaseAndExtent(name.firstChild ?? name, 0, name.firstChild ?? name, 3);
    keepSelection(doc, () => mark(doc));
    expect(selection().toString()).toBe("Out");
    selection().removeAllRanges();
    keepSelection(doc, () => clearMarks(doc));
    expect(selection().rangeCount).toBe(0);
  });
});
