// The list under "Who can read it" in the sharing dialog, as artboard 04 of
// the sharing dialog mockup (Q3N6NoyCtCJSARfDHHVPJq, version
// 1795512509-2db6) draws it: every grant of the flare, each with a Remove
// that asks in its row before it acts. The list does no I/O: the app gives
// it a `load` function that reads the grants and a `revoke` function that
// ends one (BASE-7).

/** Who a grant is to. */
export type GranteeKind = "person" | "team" | "everyone";

/** One grant, as `GET /api/grants/{id}` lists it. */
export interface GrantEntry {
  /** The person's identifier, `team:<name>`, `team:*` for a team the caller is not in, or `everyone`. */
  readonly grantee: string;
  readonly kind: GranteeKind;
  readonly role: "admin" | "reader";
  /** `dormant` for a grant to a team being deleted, which opens nothing. */
  readonly state: "active" | "dormant";
  readonly grantedBy: string;
  /** When the grant was first written, as an RFC 3339 string. */
  readonly created: string;
  /** For an everyone grant, its audience: a mail domain, or `admitted`. */
  readonly audience?: string;
}

/** What the owner may choose about everyone signed in. */
export interface EveryoneChoice {
  readonly available: boolean;
  /** The audience an everyone grant would record, when it is available. */
  readonly audience: string | undefined;
  /** The code of the refusal an everyone grant would get, when it is not. */
  readonly refusal: string | undefined;
}

export interface GrantListing {
  readonly items: readonly GrantEntry[];
  /** Present for the flare's owner alone. */
  readonly everyone?: EveryoneChoice;
}

export type GrantListResult =
  | { readonly kind: "listed"; readonly list: GrantListing }
  | { readonly kind: "failed" };

/** The body of `DELETE /api/grants/{id}` that ends one grant. */
export interface RevokeBody {
  readonly with: readonly string[];
  readonly everyone: boolean;
}

export type RevokeResult = { readonly kind: "revoked" } | { readonly kind: "failed" };

/** Reads the flare's grants. */
export type LoadGrants = () => Promise<GrantListResult>;
/** Ends one grant. */
export type Revoke = (body: RevokeBody) => Promise<RevokeResult>;

/** Where a row's Remove stands. */
export type RemoveState = "idle" | "confirming" | "removing" | "removed" | "failed";

export interface GrantRow extends GrantEntry {
  /** The row's key: the grantee, or `everyone`. */
  readonly key: string;
  /** Whether the caller may remove the grant from the dialog. */
  readonly removable: boolean;
}

/** The grantee that a team grant shows to an admin outside the team. */
export const HIDDEN_TEAM = "team:*";

/**
 * The rows of `items`. The owner may remove every grant it can name; an
 * admin may remove Reader grants only. Nobody can name a team grant that
 * shows as `team:*`, so it has no Remove.
 */
export function rowsOf(items: readonly GrantEntry[], own: boolean): readonly GrantRow[] {
  return items.map((entry) => ({
    ...entry,
    key: entry.kind === "everyone" ? "everyone" : entry.grantee,
    removable: entry.grantee !== HIDDEN_TEAM && (own || entry.role === "reader"),
  }));
}

/** The body that ends `entry`'s grant. */
export function revokeBody(entry: GrantEntry): RevokeBody {
  return entry.kind === "everyone"
    ? { with: [], everyone: true }
    : { with: [entry.grantee], everyone: false };
}

export type GrantsState =
  | { readonly state: "loading" }
  | { readonly state: "failed" }
  | {
      readonly state: "listed";
      readonly rows: readonly GrantRow[];
      readonly everyone?: EveryoneChoice;
      readonly removals: ReadonlyMap<string, RemoveState>;
    };

export interface GrantListController {
  getSnapshot(): GrantsState;
  subscribe(listener: () => void): () => void;
  /** Loads the grants, once. */
  start(): void;
  /** Loads the grants again after a failed load. */
  retry(): void;
  /** Loads the grants again, as after a Share. */
  reload(): void;
  /** Asks in the row before removing its grant. */
  ask(key: string): void;
  /** Keeps the grant the row asked about. */
  keep(key: string): void;
  /** Removes the grant the row asked about. */
  confirm(key: string): void;
  removal(key: string): RemoveState;
}

export function grantList(load: LoadGrants, revoke: Revoke, own: boolean): GrantListController {
  let state: GrantsState = { state: "loading" };
  let started = false;
  const listeners = new Set<() => void>();
  const set = (next: GrantsState) => {
    state = next;
    for (const listener of listeners) listener();
  };
  const read = async () => {
    const result = await load();
    set(
      result.kind === "listed"
        ? {
            state: "listed",
            rows: rowsOf(result.list.items, own),
            ...(result.list.everyone === undefined ? {} : { everyone: result.list.everyone }),
            removals: new Map(),
          }
        : { state: "failed" },
    );
  };
  const removal = (key: string): RemoveState =>
    state.state === "listed" ? (state.removals.get(key) ?? "idle") : "idle";
  const mark = (key: string, next: RemoveState) => {
    if (state.state !== "listed") return;
    const removals = new Map(state.removals);
    removals.set(key, next);
    set({ ...state, removals });
  };
  return {
    getSnapshot: () => state,
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    start() {
      if (started) return;
      started = true;
      void read();
    },
    retry() {
      if (state.state !== "failed") return;
      set({ state: "loading" });
      void read();
    },
    reload() {
      void read();
    },
    ask(key) {
      const row =
        state.state === "listed" ? state.rows.find((each) => each.key === key) : undefined;
      const now = removal(key);
      if (row?.removable && (now === "idle" || now === "failed")) mark(key, "confirming");
    },
    keep(key) {
      if (removal(key) === "confirming") mark(key, "idle");
    },
    confirm(key) {
      if (state.state !== "listed" || removal(key) !== "confirming") return;
      const row = state.rows.find((each) => each.key === key);
      if (!row) return;
      mark(key, "removing");
      void revoke(revokeBody(row)).then((result) =>
        mark(key, result.kind === "revoked" ? "removed" : "failed"),
      );
    },
    removal,
  };
}
