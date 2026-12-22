// The React binding of the sharing dialog, as artboards 01 to 06 of the
// sharing dialog mockup (Q3N6NoyCtCJSARfDHHVPJq, version 1795512509-2db6)
// and artboard 05b of its copy (QcF7oxYSfkEcqzZUgvxNE3) draw it. It keeps
// the headless dialog, joins it to the grant list and the suggestions, and
// turns them into props: a backdrop whose click leaves focus in the dialog,
// a modal dialog that keeps Tab inside it and closes on Escape, the field and its picks, the everyone box or the reason an
// admin has none, the refusal and no-answer alerts, the grant list, the
// footer's buttons and one polite live region for what Share and Remove
// did. Share reloads the grant list after every attempt, because a request
// that failed part way may have written some grants.
import {
  adminEveryoneNote,
  cancelText,
  closeLabel,
  dialogTitle,
  doneText,
  everyoneLine,
  fieldLabel,
  focusAfterTab,
  noAnswerDetail,
  noAnswerTitle,
  placeholder,
  readersLine,
  refusalMessage,
  sharedAnnouncement,
  shareLabel,
  teamRowLine,
  tryAgainText,
} from "@flare/headless/sharing/a11y";
import { type Grant, sharingDialog } from "@flare/headless/sharing/dialog";
import type { LoadGrants, Revoke } from "@flare/headless/sharing/grants";
import { type IdentityKind, wireName } from "@flare/headless/sharing/picks";
import type { Forget, LoadSuggestions } from "@flare/headless/sharing/suggestions";
import {
  type KeyboardEvent,
  type MouseEvent,
  type RefObject,
  useCallback,
  useEffect,
  useId,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import { type ButtonProps, type GrantListView, useGrantList } from "./useGrantList.ts";
import { type SuggestionsView, useSuggestions } from "./useSuggestions.ts";

export interface SharingDialogOptions {
  /** The flare's title. */
  readonly title: string;
  readonly identity: IdentityKind;
  /** Whether the caller owns the flare; an admin does not. */
  readonly own: boolean;
  /** The caller's identifier. */
  readonly viewer: string;
  readonly grant: Grant;
  readonly loadGrants: LoadGrants;
  readonly revoke: Revoke;
  readonly suggest: LoadSuggestions;
  readonly forget: Forget;
  readonly onClose: () => void;
  /** Reads the wall-clock time in milliseconds; the app passes its clock's owner (BASE-7). */
  readonly now: () => number;
  /** Writes a grant's creation time as a row shows it; the default is "24 Nov". */
  readonly formatDate?: (iso: string) => string;
}

export interface PickView {
  readonly name: string;
  readonly kind: "person" | "team" | "typed";
  /** Whether Flare refused this name. */
  readonly bad: boolean;
  readonly chipProps: { readonly "aria-invalid"?: true; readonly "aria-describedby"?: string };
  readonly removeProps: ButtonProps & { readonly "aria-label": string };
}

export type EveryoneView =
  | { readonly kind: "none" }
  | { readonly kind: "note"; readonly note: string }
  | {
      readonly kind: "box";
      readonly off: boolean;
      readonly label: string;
      readonly detail: string;
      readonly inputProps: {
        readonly id: string;
        readonly type: "checkbox";
        readonly checked: boolean;
        readonly disabled: boolean;
        readonly onChange: () => void;
      };
    };

export interface SharingDialogProps {
  /** The props of the backdrop the dialog sits on. */
  readonly backdropProps: {
    readonly onMouseDown: (event: MouseEvent<HTMLDivElement>) => void;
  };
  readonly dialogProps: {
    readonly ref: RefObject<HTMLDivElement | null>;
    readonly role: "dialog";
    readonly "aria-modal": true;
    readonly "aria-labelledby": string;
    /** Lets a click on the dialog's text keep focus in it, without a tab stop. */
    readonly tabIndex: -1;
    readonly onKeyDown: (event: KeyboardEvent<HTMLDivElement>) => void;
  };
  readonly titleProps: {
    readonly id: string;
    readonly children: string;
    readonly ref: RefObject<HTMLHeadingElement | null>;
    readonly tabIndex: -1;
  };
  /** Who can read the flare now. */
  readonly readers: string;
  readonly closeProps: ButtonProps & { readonly "aria-label": string };
  readonly field: {
    readonly labelProps: { readonly htmlFor: string; readonly children: string };
    readonly inputProps: SuggestionsView["inputProps"] & { readonly placeholder: string };
    readonly picks: readonly PickView[];
    readonly hint?: string;
  };
  readonly suggestions?: NonNullable<SuggestionsView["listbox"]>;
  readonly refusal?: {
    readonly alertProps: { readonly id: string; readonly role: "alert" };
    readonly title: string;
    readonly detail: string;
    readonly code: string;
  };
  readonly noAnswer?: {
    readonly alertProps: { readonly role: "alert" };
    readonly title: string;
    readonly detail: string;
    readonly retryProps: ButtonProps;
  };
  readonly everyone: EveryoneView;
  readonly grants: GrantListView;
  readonly cancelProps: ButtonProps;
  /** Absent once a Share went through and nothing new is picked. */
  readonly shareProps?: ButtonProps & { readonly "aria-disabled": boolean };
  readonly announcementProps: {
    readonly role: "status";
    readonly "aria-live": "polite";
    readonly children: string;
  };
}

const FOCUSABLE =
  'button:not([disabled]):not([tabindex="-1"]), input:not([disabled]), a[href], [tabindex]:not([tabindex="-1"])';

const shortDate = (iso: string) =>
  new Date(iso).toLocaleDateString("en-GB", { day: "numeric", month: "short" });

export function useSharingDialog(options: SharingDialogOptions): SharingDialogProps {
  const { title, identity, own, viewer, onClose } = options;
  const { now } = options;
  const titleId = useId();
  const alertId = useId();
  const everyoneId = useId();
  const dialogRef = useRef<HTMLDivElement | null>(null);
  const titleRef = useRef<HTMLHeadingElement | null>(null);
  // A Share that goes through takes the Share button away, so focus moves
  // to Done, the Cancel button relabelled, unless it is already elsewhere
  // in the dialog.
  const cancelRef = useRef<HTMLButtonElement | null>(null);
  const toDone = useRef(false);
  const [announcement, setAnnouncement] = useState("");
  const [dialog] = useState(() => sharingDialog(options.grant));
  const state = useSyncExternalStore(dialog.subscribe, dialog.getSnapshot);

  const grants = useGrantList({
    loadGrants: options.loadGrants,
    revoke: options.revoke,
    own,
    viewer,
    formatDate: options.formatDate ?? shortDate,
    onAnnounce: setAnnouncement,
    focusHeading: () => titleRef.current?.focus(),
  });
  const picked = state.picks.map(wireName);
  const suggestions = useSuggestions({
    identity,
    suggest: options.suggest,
    forget: options.forget,
    picked,
    granted: grants.granted,
    onPick: dialog.pick,
    onAnnounce: setAnnouncement,
    now,
  });

  const choice = grants.everyone;
  // An everyone grant that exists hides the box, so it cannot be ticked.
  const offered = (choice?.available ?? false) && grants.counts.everyone === undefined;
  useEffect(() => dialog.offerEveryone(offered), [dialog, offered]);
  const focusField = suggestions.inputProps.ref;
  useEffect(() => focusField.current?.focus(), [focusField]);

  const { reload } = grants;
  const share = useCallback(async () => {
    const before = dialog.getSnapshot();
    toDone.current = true;
    const sent = await dialog.share();
    if (!sent) toDone.current = false;
    if (sent) setAnnouncement(sharedAnnouncement(before.picks.length, before.everyone));
    reload();
  }, [dialog, reload]);

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key === "Escape") {
      event.preventDefault();
      onClose();
      return;
    }
    if (event.key !== "Tab" || dialogRef.current === null) return;
    const controls = [...dialogRef.current.querySelectorAll<HTMLElement>(FOCUSABLE)];
    const current = controls.findIndex((control) => control === document.activeElement);
    const next = controls[focusAfterTab(current, controls.length, event.shiftKey)];
    if (next) {
      event.preventDefault();
      next.focus();
    }
  };

  const phase = state.phase;
  const refused = phase.phase === "failed" && phase.failure === "refused" ? phase : undefined;
  const picks: PickView[] = state.picks.map((pick) => {
    const name = wireName(pick);
    const bad = refused?.refused === name;
    return {
      name,
      kind: pick.kind,
      bad,
      chipProps: bad ? { "aria-invalid": true, "aria-describedby": alertId } : {},
      removeProps: {
        type: "button",
        onClick: () => dialog.unpick(name),
        children: "×",
        "aria-label": `Remove ${name}`,
      },
    };
  });

  let everyone: EveryoneView = { kind: "none" };
  if (grants.state === "listed" && grants.counts.everyone === undefined) {
    if (choice === undefined) {
      everyone = own ? { kind: "none" } : { kind: "note", note: adminEveryoneNote };
    } else {
      const line = everyoneLine(choice, state.everyone);
      everyone = {
        kind: "box",
        off: !choice.available,
        ...line,
        inputProps: {
          id: everyoneId,
          type: "checkbox",
          checked: state.everyone,
          disabled: !choice.available,
          onChange: () => dialog.setEveryone(!state.everyone),
        },
      };
    }
  }

  const sentAndIdle = phase.phase === "sent" && state.picks.length === 0 && !state.everyone;
  useEffect(() => {
    if (!sentAndIdle || !toDone.current) return;
    toDone.current = false;
    const active = document.activeElement;
    if (active === null || !dialogRef.current?.contains(active)) cancelRef.current?.focus();
  }, [sentAndIdle]);
  const canShare = dialog.canShare();
  const refusal = refused
    ? {
        alertProps: { id: alertId, role: "alert" as const },
        ...refusalMessage(refused.code, refused.refused),
        code: refused.code,
      }
    : undefined;

  return {
    // A press on the backdrop itself would move focus to the page body,
    // where Escape and Tab no longer reach the dialog, so it moves nothing.
    backdropProps: {
      onMouseDown: (event) => {
        if (event.target === event.currentTarget) event.preventDefault();
      },
    },
    dialogProps: {
      ref: dialogRef,
      role: "dialog",
      "aria-modal": true,
      "aria-labelledby": titleId,
      tabIndex: -1,
      onKeyDown,
    },
    titleProps: { id: titleId, children: dialogTitle(title), ref: titleRef, tabIndex: -1 },
    readers: readersLine(grants.counts),
    closeProps: { type: "button", onClick: onClose, children: "×", "aria-label": closeLabel },
    field: {
      labelProps: { htmlFor: suggestions.inputProps.id, children: fieldLabel },
      inputProps: {
        ...suggestions.inputProps,
        placeholder: placeholder(identity, picks.length > 0),
      },
      picks,
      ...(suggestions.hint === undefined ? {} : { hint: suggestions.hint }),
    },
    ...(suggestions.listbox === undefined ? {} : { suggestions: suggestions.listbox }),
    ...(refusal === undefined ? {} : { refusal }),
    ...(phase.phase === "failed" && phase.failure === "no-answer"
      ? {
          noAnswer: {
            alertProps: { role: "alert" as const },
            title: noAnswerTitle,
            detail: noAnswerDetail,
            retryProps: {
              type: "button" as const,
              onClick: () => void share(),
              children: tryAgainText,
            },
          },
        }
      : {}),
    everyone,
    grants: {
      ...grants,
      rows: grants.rows.map((row) =>
        row.row.kind === "team" && row.removal === "idle"
          ? {
              ...row,
              line: teamRowLine(
                suggestions.members.get(row.row.grantee.replace(/^team:/, "")),
                row.line,
              ),
            }
          : row,
      ),
    },
    cancelProps: {
      type: "button",
      onClick: onClose,
      ref: cancelRef,
      children: sentAndIdle ? doneText : cancelText,
    },
    ...(sentAndIdle
      ? {}
      : {
          shareProps: {
            type: "button" as const,
            "aria-disabled": !canShare,
            onClick: () => {
              if (canShare) void share();
            },
            children: shareLabel(state.picks.length, state.everyone),
          },
        }),
    announcementProps: { role: "status", "aria-live": "polite", children: announcement },
  };
}
