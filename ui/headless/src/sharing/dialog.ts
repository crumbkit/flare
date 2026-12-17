// The sharing dialog's picks and its Share, as artboards 01, 03 and 05 of
// the sharing dialog mockup (Q3N6NoyCtCJSARfDHHVPJq, version
// 1795512509-2db6) draw them: the owner picks people, teams and everyone,
// and Share sends them in one grant request. A refusal keeps every pick and
// marks the refused name; a request with no answer keeps every pick and
// offers Try again. The dialog does no I/O: the app gives it a `grant`
// function (BASE-7).
import { addPick, type Pick, removePick, wireName } from "./picks.ts";

/** The body of `POST /api/grants/{id}`. `everyone` in `with` names everyone signed in. */
export interface GrantRequest {
  readonly with: readonly string[];
}

/**
 * What a grant request did. `refused` carries the problem's code and its
 * detail, which names the refused identifier for a recipient refusal.
 */
export type GrantOutcome =
  | { readonly kind: "granted" }
  | { readonly kind: "refused"; readonly code: string; readonly detail?: string }
  | { readonly kind: "no-answer" };

/** Sends one grant request. */
export type Grant = (request: GrantRequest) => Promise<GrantOutcome>;

export type DialogPhase =
  | { readonly phase: "editing" }
  | { readonly phase: "sending" }
  | { readonly phase: "failed"; readonly failure: "no-answer" }
  | {
      readonly phase: "failed";
      readonly failure: "refused";
      readonly code: string;
      /** The refused pick's name, when the refusal names one of the picks. */
      readonly refused?: string;
    }
  | { readonly phase: "sent"; readonly count: number; readonly everyone: boolean };

export interface DialogState {
  readonly picks: readonly Pick[];
  readonly everyone: boolean;
  readonly phase: DialogPhase;
}

export interface SharingDialogController {
  getSnapshot(): DialogState;
  subscribe(listener: () => void): () => void;
  pick(pick: Pick): void;
  /** Removes the pick that `name` names. */
  unpick(name: string): void;
  /** Ticks or clears the everyone box, when the deployment offers it. */
  setEveryone(everyone: boolean): void;
  /** Whether the deployment offers the everyone box to this caller. */
  offerEveryone(offered: boolean): void;
  canShare(): boolean;
  /** Sends the picks, and answers whether Flare granted them all. */
  share(): Promise<boolean>;
}

/** The pick of `picks` whose name begins the refusal's detail, as in "an is not an email address". */
function refusedName(picks: readonly Pick[], detail: string | undefined): string | undefined {
  if (detail === undefined) return undefined;
  return picks.map(wireName).find((name) => detail.startsWith(`${name} is not`));
}

export function sharingDialog(grant: Grant): SharingDialogController {
  let state: DialogState = { picks: [], everyone: false, phase: { phase: "editing" } };
  let offered = true;
  const listeners = new Set<() => void>();
  const set = (next: DialogState) => {
    state = next;
    for (const listener of listeners) listener();
  };
  const sending = () => state.phase.phase === "sending";
  const canShare = () => !sending() && (state.picks.length > 0 || state.everyone);
  return {
    getSnapshot: () => state,
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    pick(pick) {
      if (sending()) return;
      const picks = addPick(state.picks, pick);
      const phase = state.phase.phase === "sent" ? { phase: "editing" as const } : state.phase;
      set({ ...state, picks, phase });
    },
    unpick(name) {
      if (sending()) return;
      const refused = state.phase.phase === "failed" && state.phase.failure === "refused";
      const phase =
        refused && "refused" in state.phase && state.phase.refused === name
          ? { phase: "editing" as const }
          : state.phase;
      set({ ...state, picks: removePick(state.picks, name), phase });
    },
    setEveryone(everyone) {
      if (sending() || (everyone && !offered)) return;
      set({ ...state, everyone });
    },
    offerEveryone(offer) {
      offered = offer;
      if (!offer && state.everyone) set({ ...state, everyone: false });
    },
    canShare,
    async share() {
      if (!canShare()) return false;
      const named = state.picks.map(wireName);
      const everyone = state.everyone;
      const request = { with: everyone ? [...named, "everyone"] : named };
      set({ ...state, phase: { phase: "sending" } });
      const outcome = await grant(request);
      switch (outcome.kind) {
        case "granted":
          set({
            picks: [],
            everyone: false,
            phase: { phase: "sent", count: named.length, everyone },
          });
          return true;
        case "no-answer":
          set({ ...state, phase: { phase: "failed", failure: "no-answer" } });
          return false;
        case "refused": {
          const refused = refusedName(state.picks, outcome.detail);
          set({
            ...state,
            phase: {
              phase: "failed",
              failure: "refused",
              code: outcome.code,
              ...(refused === undefined ? {} : { refused }),
            },
          });
          return false;
        }
      }
    },
  };
}
