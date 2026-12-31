// The parts of the reading page that the comments draw on: the article, the
// margin beside it and the comments section after it. The server writes the
// article and the section; the margin is added here, so a page whose script
// does not run keeps the server's layout.

import { keepSelection } from "./pageDom.ts";

export interface ReadingHost {
  /** The article that holds the page's title and the share's Markdown. */
  readonly article: HTMLElement;
  /** The element in the article that holds the rendered Markdown alone. */
  readonly rendered: HTMLElement;
  /** The margin beside the article, where cards on its text show on a wide page. */
  readonly margin: HTMLElement;
  /** The comments section after the article. */
  readonly section: HTMLElement;
  /** The version the page shows. */
  readonly version: number;
}

/**
 * The host of `document`'s reading page, with the article and a new margin
 * put side by side in a `.with-margin` box, or undefined for a page with no
 * article or no comments section.
 */
export function readingHost(document: Document): ReadingHost | undefined {
  const article = document.querySelector<HTMLElement>("main article.doc");
  const section = document.querySelector<HTMLElement>("section#comments[data-flare]");
  const version = Number(section?.dataset.version);
  if (article === null || section === null || !Number.isInteger(version) || version < 1) {
    return undefined;
  }
  // An uploaded HTML share's article holds a frame and no rendered
  // Markdown, so its rendered element is an empty one outside the page,
  // where no selection and no comment finds text.
  const rendered =
    article.querySelector<HTMLElement>(":scope > div.rendered") ?? document.createElement("div");
  let box = article.parentElement;
  if (!box?.classList.contains("with-margin")) {
    const made = document.createElement("div");
    made.className = "with-margin";
    // The reader may have selected text before this script ran.
    keepSelection(article, () => {
      article.replaceWith(made);
      made.append(article);
    });
    box = made;
  }
  let margin = box.querySelector<HTMLElement>(":scope > aside.margin");
  if (margin === null) {
    margin = document.createElement("aside");
    margin.className = "margin";
    box.append(margin);
  }
  return { article, rendered, margin, section, version };
}
