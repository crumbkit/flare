import { navCount } from "@flare/headless/inbox/a11y";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { InboxPage } from "./inbox/Page.tsx";

// The Inbox entry, which the Inbox page loads. It draws the Inbox in place
// of the heading and loading line the server wrote in `main#inbox`, and
// writes the count of new rows beside the header's Inbox link, which stays
// hidden while nothing is new. A page without that element is left alone.

const main = document.querySelector<HTMLElement>("main#inbox");
const count = document.querySelector<HTMLElement>(".bar nav a[aria-current] .count");
const showFresh = (fresh: number) => {
  if (!count) return;
  count.textContent = navCount(fresh);
  count.hidden = fresh === 0;
};
if (main) {
  createRoot(main).render(
    <StrictMode>
      <InboxPage onFresh={showFresh} />
    </StrictMode>,
  );
}
