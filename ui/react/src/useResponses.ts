// The React binding of the responses section. It keeps one list from the
// headless core, loads its first page when the section mounts, and turns
// the list's state into props for the heading's status, the load-failure
// alert, the list named by the heading, Show more and the live region that
// announces what Show more added.
import {
  addedAnnouncement,
  failedMessage,
  loadingMoreText,
  loadingStatus,
  moreFailedMessage,
  moreText,
  responsesHeading,
  responsesSummary,
  retryText,
  signedOutMessage,
} from "@flare/headless/responses/a11y";
import {
  type LoadResponses,
  type ResponseRow,
  responsesList,
} from "@flare/headless/responses/list";
import { useEffect, useState, useSyncExternalStore } from "react";

interface ButtonProps {
  readonly type: "button";
  readonly onClick: () => void;
  readonly children: string;
}

export type ResponsesView =
  /** No section: no response is visible, or the reader can no longer open the page. */
  | { readonly state: "hidden" }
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
  | {
      readonly state: "listed";
      readonly rows: readonly ResponseRow[];
      readonly summary: string;
      readonly listProps: { readonly "aria-labelledby": string };
      /** Absent when no page follows. */
      readonly moreProps?: ButtonProps & { readonly "aria-busy"?: true };
      /** The line under the list when the last Show more failed. */
      readonly moreFailed?: string;
      readonly announcementProps: { readonly role: "status"; readonly children: string };
    };

export interface ResponsesProps {
  readonly heading: string;
  readonly sectionProps: { readonly "aria-busy"?: true };
  readonly view: ResponsesView;
}

/**
 * The responses section's props, reading pages with `load`. `headingId` is
 * the id of the heading that names the list.
 */
export function useResponses(load: LoadResponses, headingId: string): ResponsesProps {
  const [list] = useState(() => responsesList(load));
  const state = useSyncExternalStore(list.subscribe, list.getSnapshot);
  useEffect(() => list.start(), [list]);

  let view: ResponsesView;
  switch (state.state) {
    case "none":
    case "gone":
      view = { state: "hidden" };
      break;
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
              retryProps: { type: "button", onClick: list.retry, children: retryText },
            };
      break;
    case "listed": {
      const following = state.more !== "none";
      const loadingMore = state.more === "loading";
      view = {
        state: "listed",
        rows: state.rows,
        summary: responsesSummary(state.rows.length, following),
        listProps: { "aria-labelledby": headingId },
        ...(following
          ? {
              moreProps: {
                type: "button",
                onClick: list.more,
                children: loadingMore ? loadingMoreText : moreText,
                ...(loadingMore ? { "aria-busy": true } : {}),
              },
            }
          : {}),
        ...(state.more === "failed" ? { moreFailed: moreFailedMessage } : {}),
        announcementProps: {
          role: "status",
          children: state.added === undefined ? "" : addedAnnouncement(state.added),
        },
      };
      break;
    }
  }

  return {
    heading: responsesHeading,
    sectionProps: state.state === "loading" ? { "aria-busy": true } : {},
    view,
  };
}
