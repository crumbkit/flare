import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { forgetter, granter, grantsLoader, revoker, suggester } from "./api/sharing.ts";
import { ShareButton } from "./sharing/ShareButton.tsx";

// The sharing entry, which a reading page loads for the flare's owner and
// its admins. It draws the Share button in the placeholder the server wrote
// in the header, reading the flare, its title, whether the reader owns it
// and the deployment's identifier kind from the placeholder's data
// attributes, and the reader from the header's initials. A page without the
// placeholder is left alone.

const slot = document.querySelector<HTMLElement>(".share-slot[data-share-flare]");
const viewer = document.querySelector<HTMLElement>(".bar .who")?.title ?? "";
if (slot) {
  const flare = slot.dataset.shareFlare ?? "";
  createRoot(slot).render(
    <StrictMode>
      <ShareButton
        flare={flare}
        title={slot.dataset.shareTitle ?? ""}
        own={slot.dataset.shareOwn === "true"}
        identity={slot.dataset.shareIdentity === "username" ? "username" : "email"}
        viewer={viewer}
        origin={window.location.origin}
        api={{
          grant: granter(flare),
          loadGrants: grantsLoader(flare),
          revoke: revoker(flare),
          suggest: suggester(),
          forget: forgetter(),
        }}
      />
    </StrictMode>,
  );
}
