// The React binding of the Inbox. It keeps one Inbox from the headless
// core, loads it when the page mounts, tells the page how many rows are new
// so the header can show the count, and turns the Inbox's state into props
// for the loading status, the failure alert, the summary, the filter
// buttons, the list, Show more, the 500 limit note and the live region that
// announces what Show more added.
import { usePressed } from "@crumbkit/ui/react";
import {
  addedAnnouncement,
  emptyFilterMessage,
  emptyMessage,
  failedMessage,
  filterLabel,
  filtersLabel,
  inboxHeading,
  inboxSummary,
  limitNote,
  listLabel,
  loadingStatus,
  moreText,
  retryText,
  signedOutMessage,
} from "@flare/headless/inbox/a11y";
import {
  counts,
  type InboxFilter,
  type InboxRow,
  inboxList,
  type LoadInbox,
  shown,
} from "@flare/headless/inbox/list";
import { useEffect, useState, useSyncExternalStore } from "react";

interface ButtonProps {
  readonly type: "button";
  readonly onClick: () => void;
  readonly children: string;
}

/** One filter button, with the filter it shows. */
export interface FilterProps extends ButtonProps {
  readonly filter: InboxFilter;
  readonly "aria-pressed": boolean;
}

const FILTERS: readonly InboxFilter[] = ["all", "new", "responses"];

export type InboxView =
  | {
      readonly state: "loading";
      readonly statusProps: { readonly role: "status"; readonly children: string };
    }
  | {
      readonly state: "failed";
      readonly alertProps: { readonly role: "alert" };
      readonly message: string;
      /** Absent when the server would answer the same again, as for an ended session. */
      readonly retryProps?: ButtonProps;
    }
  | { readonly state: "empty"; readonly message: string }
  | {
      readonly state: "listed";
      readonly summary: string;
      readonly filtersProps: { readonly role: "group"; readonly "aria-label": string };
      readonly filters: readonly FilterProps[];
      readonly rows: readonly InboxRow[];
      readonly listProps: { readonly "aria-label": string };
      /** What the page says in place of the list when the filter has no row. */
      readonly emptyFilter?: string;
      /** Absent when no more of the filter's rows follow. */
      readonly moreProps?: ButtonProps;
      /** Present when more flares are shared than the Inbox holds. */
      readonly limitNote?: string;
      readonly announcementProps: { readonly role: "status"; readonly children: string };
    };

export interface InboxProps {
  readonly heading: string;
  readonly mainProps: { readonly "aria-busy"?: true };
  readonly view: InboxView;
}

/**
 * The Inbox page's props, reading the Inbox with `load`. `onFresh` hears
 * the count of new rows each time it changes, and 0 for an empty Inbox.
 */
export function useInbox(load: LoadInbox, onFresh: (fresh: number) => void): InboxProps {
  const [inbox] = useState(() => inboxList(load));
  const state = useSyncExternalStore(inbox.subscribe, inbox.getSnapshot);
  useEffect(() => inbox.start(), [inbox]);
  const pressed = usePressed<InboxFilter>({
    mode: "one",
    value: state.state === "listed" ? state.filter : "all",
    onChange: inbox.filter,
  });
  const tally = state.state === "listed" ? counts(state.rows) : undefined;
  const fresh = tally?.new ?? (state.state === "empty" ? 0 : undefined);
  useEffect(() => {
    if (fresh !== undefined) onFresh(fresh);
  }, [fresh, onFresh]);

  let view: InboxView;
  switch (state.state) {
    case "loading":
      view = { state: "loading", statusProps: { role: "status", children: loadingStatus } };
      break;
    case "failed":
      view =
        state.failure === "signed-out"
          ? { state: "failed", alertProps: { role: "alert" }, message: signedOutMessage }
          : {
              state: "failed",
              alertProps: { role: "alert" },
              message: failedMessage,
              retryProps: { type: "button", onClick: inbox.retry, children: retryText },
            };
      break;
    case "empty":
      view = { state: "empty", message: emptyMessage };
      break;
    case "listed": {
      const all = counts(state.rows);
      const visible = shown(state);
      view = {
        state: "listed",
        summary: inboxSummary(all.all, all.new),
        filtersProps: { role: "group", "aria-label": filtersLabel },
        filters: FILTERS.map((filter) => ({
          filter,
          ...pressed.getButtonProps(filter),
          children: filterLabel(filter, all[filter]),
        })),
        rows: visible.rows,
        listProps: { "aria-label": listLabel },
        ...(visible.rows.length === 0 && state.filter !== "all"
          ? { emptyFilter: emptyFilterMessage(state.filter) }
          : {}),
        ...(visible.following
          ? { moreProps: { type: "button", onClick: inbox.more, children: moreText } }
          : {}),
        ...(state.more ? { limitNote } : {}),
        announcementProps: {
          role: "status",
          children: visible.added === undefined ? "" : addedAnnouncement(visible.added),
        },
      };
      break;
    }
  }

  return {
    heading: inboxHeading,
    mainProps: state.state === "loading" ? { "aria-busy": true } : {},
    view,
  };
}
