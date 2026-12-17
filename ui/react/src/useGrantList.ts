// The React binding of the list under "Who can read it" in the sharing
// dialog, as artboard 04 of the sharing dialog mockup
// (Q3N6NoyCtCJSARfDHHVPJq, version 1795512509-2db6) draws it. It keeps one
// grant list from the headless core, loads it when the dialog mounts, and
// turns each grant into a row's name, its line and its Remove, Keep and
// confirming Remove buttons. It tells `onAnnounce` what a removal did, for
// the dialog's one live region. Remove moves focus to the confirming
// Remove, and Keep moves it back to the row's Remove. A confirmed Remove
// takes its button away, so focus moves to the row's status line while it shows, then to the next
// row's Remove button, then to the dialog heading.
import {
  addedLine,
  confirmQuestion,
  everyoneLabel,
  grantsLabel,
  hiddenTeamText,
  keepText,
  loadingText,
  removedLine,
  removeFailedText,
  removeText,
  retryText,
  roleLabel,
  youText,
} from "@flare/headless/sharing/a11y";
import {
  type EveryoneChoice,
  type GrantRow,
  grantList,
  HIDDEN_TEAM,
  type LoadGrants,
  type RemoveState,
  type Revoke,
} from "@flare/headless/sharing/grants";
import { type Ref, useEffect, useId, useRef, useState, useSyncExternalStore } from "react";

export interface ButtonProps {
  readonly type: "button";
  readonly onClick: () => void;
  readonly children: string;
  readonly "aria-label"?: string;
  readonly "aria-describedby"?: string;
  readonly ref?: Ref<HTMLButtonElement>;
}

export interface GrantRowView {
  readonly key: string;
  readonly row: GrantRow;
  readonly name: string;
  /** Who added it and when, or the row's question, or what its removal did. */
  readonly line: string;
  /** The props of the element that shows `line`, which focus can reach. */
  readonly lineProps: {
    readonly id: string;
    readonly ref: Ref<HTMLElement>;
    readonly tabIndex: -1;
  };
  readonly role: string;
  readonly removal: RemoveState;
  readonly removeProps?: ButtonProps;
  readonly confirmProps?: ButtonProps;
  readonly keepProps?: ButtonProps;
}

export interface GrantListView {
  readonly label: string;
  readonly state: "loading" | "failed" | "listed";
  readonly listProps: { readonly "aria-label": string; readonly "aria-busy"?: true };
  readonly loadingText?: string;
  readonly retryProps?: ButtonProps;
  readonly rows: readonly GrantRowView[];
  /** The grantees the flare has, which the suggestions leave out. */
  readonly granted: readonly string[];
  /** Who can read the flare besides its owner, counting the grants not removed. */
  readonly counts: {
    readonly people: number;
    readonly teams: number;
    readonly everyone: string | undefined;
  };
  readonly everyone: EveryoneChoice | undefined;
  readonly reload: () => void;
}

export interface GrantListOptions {
  readonly loadGrants: LoadGrants;
  readonly revoke: Revoke;
  readonly own: boolean;
  /** The caller's identifier, whose row says You. */
  readonly viewer: string;
  /** Writes a grant's RFC 3339 creation time as the row shows it, such as "24 Nov". */
  readonly formatDate: (iso: string) => string;
  readonly onAnnounce: (text: string) => void;
  /** Moves focus to the dialog heading, once no grant row is left to hold it. */
  readonly focusHeading: () => void;
}

/**
 * Where focus goes after a confirmed Remove: the row's line, then a later
 * row. `focused` says whether the line holds focus, so a reload that takes
 * the line away moves focus only from inside the dialog. A blur leaves the
 * line only while it stays in the page, because a removal blurs it too.
 */
interface Held {
  readonly key: string;
  readonly after: readonly string[];
  placed: boolean;
  focused: boolean;
}

/** The button of row `key` that takes focus once the row has redrawn. */
interface Move {
  readonly key: string;
  readonly to: "confirm" | "remove";
}

/** The name a row shows for `row`. */
export function grantName(row: GrantRow, viewer: string): string {
  if (row.kind === "everyone") return everyoneLabel(row.audience);
  if (row.grantee === HIDDEN_TEAM) return hiddenTeamText;
  if (row.grantee === viewer) return youText;
  return row.grantee;
}

export function useGrantList(options: GrantListOptions): GrantListView {
  const { loadGrants, revoke, own, viewer, formatDate, onAnnounce, focusHeading } = options;
  const [list] = useState(() =>
    grantList(
      loadGrants,
      async (body) => {
        const result = await revoke(body);
        const named = body.with[0] ?? "";
        const name = named === "everyone" ? everyoneLabel(undefined) : named;
        onAnnounce(result.kind === "revoked" ? removedLine(name) : removeFailedText);
        return result;
      },
      own,
    ),
  );
  const state = useSyncExternalStore(list.subscribe, list.getSnapshot);
  useEffect(() => list.start(), [list]);
  const ids = useId();
  const lines = useRef(new Map<string, HTMLElement>());
  const removes = useRef(new Map<string, HTMLButtonElement>());
  const confirms = useRef(new Map<string, HTMLButtonElement>());
  const move = useRef<Move | undefined>(undefined);
  useEffect(() => {
    const target = move.current;
    if (target === undefined) return;
    move.current = undefined;
    (target.to === "confirm" ? confirms : removes).current.get(target.key)?.focus();
  });
  const held = useRef<Held | undefined>(undefined);
  useEffect(() => {
    const hold = held.current;
    if (hold === undefined) return;
    const line = lines.current.get(hold.key);
    if (line) {
      if (hold.placed) return;
      hold.placed = true;
      line.addEventListener("focus", () => {
        hold.focused = true;
      });
      line.addEventListener("blur", () =>
        queueMicrotask(() => {
          if (line.isConnected) hold.focused = false;
        }),
      );
      line.focus();
      return;
    }
    held.current = undefined;
    const active = document.activeElement;
    if (!hold.focused || (active !== null && active !== document.body)) return;
    const next = hold.after.map((key) => removes.current.get(key)).find(Boolean);
    if (next) next.focus();
    else focusHeading();
  });
  const keep =
    <E extends HTMLElement>(map: Map<string, E>, key: string) =>
    (element: E | null) => {
      if (element) map.set(key, element);
      else map.delete(key);
    };

  const label = grantsLabel;
  const empty = { people: 0, teams: 0, everyone: undefined };
  if (state.state === "loading") {
    return {
      label,
      state: "loading",
      listProps: { "aria-label": label, "aria-busy": true },
      loadingText,
      rows: [],
      granted: [],
      counts: empty,
      everyone: undefined,
      reload: list.reload,
    };
  }
  if (state.state === "failed") {
    return {
      label,
      state: "failed",
      listProps: { "aria-label": label },
      retryProps: { type: "button", onClick: list.retry, children: retryText },
      rows: [],
      granted: [],
      counts: empty,
      everyone: undefined,
      reload: list.reload,
    };
  }
  const standing = state.rows.filter((row) => state.removals.get(row.key) !== "removed");
  const everyoneRow = standing.find((row) => row.kind === "everyone");
  return {
    label,
    state: "listed",
    listProps: { "aria-label": label },
    rows: state.rows.map((row) => rowView(row, state.removals.get(row.key) ?? "idle")),
    granted: standing.map((row) => row.grantee),
    counts: {
      people: standing.filter((row) => row.kind === "person").length,
      teams: standing.filter((row) => row.kind === "team").length,
      everyone: everyoneRow === undefined ? undefined : (everyoneRow.audience ?? "signed-in"),
    },
    everyone: state.everyone,
    reload: list.reload,
  };

  function rowView(row: GrantRow, removal: RemoveState): GrantRowView {
    const name = grantName(row, viewer);
    // The confirming Remove names this line, which asks the question, as
    // its description.
    const lineId = `${ids}line-${encodeURIComponent(row.key)}`;
    const lineText: Record<RemoveState, string> = {
      idle: addedLine(row.grantedBy, viewer, formatDate(row.created)),
      confirming: confirmQuestion(name),
      removing: confirmQuestion(name),
      removed: removedLine(name),
      failed: removeFailedText,
    };
    const ask =
      row.removable && (removal === "idle" || removal === "failed")
        ? {
            removeProps: {
              type: "button" as const,
              onClick: () => {
                move.current = { key: row.key, to: "confirm" };
                list.ask(row.key);
              },
              children: removeText,
              "aria-label": `${removeText} ${name}`,
              ref: keep(removes.current, row.key),
            },
          }
        : {};
    const confirming =
      removal === "confirming"
        ? {
            confirmProps: {
              type: "button" as const,
              onClick: () => {
                const keys = state.state === "listed" ? state.rows.map((each) => each.key) : [];
                held.current = {
                  key: row.key,
                  after: keys.slice(keys.indexOf(row.key) + 1),
                  placed: false,
                  focused: false,
                };
                list.confirm(row.key);
              },
              children: removeText,
              "aria-describedby": lineId,
              ref: keep(confirms.current, row.key),
            },
            keepProps: {
              type: "button" as const,
              onClick: () => {
                move.current = { key: row.key, to: "remove" };
                list.keep(row.key);
              },
              children: keepText,
            },
          }
        : {};
    return {
      key: row.key,
      row,
      name,
      line: lineText[removal],
      lineProps: { id: lineId, ref: keep(lines.current, row.key), tabIndex: -1 },
      role: roleLabel(row.role),
      removal,
      ...ask,
      ...confirming,
    };
  }
}
