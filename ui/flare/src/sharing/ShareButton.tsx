// The Share button in a reading page's header, for the flare's owner and
// its admins, and the sharing dialog it opens. The dialog draws in a layer
// over the page; closing it returns focus to the button.
import type { Grant } from "@flare/headless/sharing/dialog";
import type { LoadGrants, Revoke } from "@flare/headless/sharing/grants";
import type { IdentityKind } from "@flare/headless/sharing/picks";
import type { Forget, LoadSuggestions } from "@flare/headless/sharing/suggestions";
import { useRef, useState } from "react";
import { createPortal } from "react-dom";
import { SharingDialog } from "./SharingDialog.tsx";

/** The functions the dialog calls, which src/api/sharing.ts builds for a page. */
export interface SharingApi {
  readonly grant: Grant;
  readonly loadGrants: LoadGrants;
  readonly revoke: Revoke;
  readonly suggest: LoadSuggestions;
  readonly forget: Forget;
}

export interface ShareButtonProps {
  readonly flare: string;
  readonly title: string;
  readonly own: boolean;
  readonly identity: IdentityKind;
  readonly viewer: string;
  /** The site's origin, which the flare's link starts with. */
  readonly origin: string;
  readonly api: SharingApi;
  readonly now?: () => number;
}

export function ShareButton(props: ShareButtonProps) {
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement | null>(null);
  const close = () => {
    setOpen(false);
    button.current?.focus();
  };
  return (
    <>
      <button
        ref={button}
        type="button"
        className="share-open"
        aria-haspopup="dialog"
        onClick={() => setOpen(true)}
      >
        Share
      </button>
      {open &&
        createPortal(
          <div className="sharing">
            <SharingDialog {...props} onClose={close} />
          </div>,
          document.body,
        )}
    </>
  );
}
