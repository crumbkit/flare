// The Inbox page, as artboard 05 of Flare mockup v2 (Dra1jx7KZfqQRZJ4AfUowd,
// version 1795398722-d0da) draws it: the heading with how many flares are
// shared with the reader and how many have something new, the filters All,
// New and Responses to mine with their counts, and the list of flares,
// newest activity first. A new row has a dot and one chip that says what is
// new; any other row shows its comment count.
import { now as clockNow } from "@crumbkit/web/clock";
import {
  commentCount,
  freshChip,
  newDotLabel,
  respondsToText,
  sharedWith,
} from "@flare/headless/inbox/a11y";
import type { InboxRow } from "@flare/headless/inbox/list";
import { formatLabel } from "@flare/headless/responses/a11y";
import { useInbox } from "@flare/react/useInbox";
import { Fragment, useState } from "react";
import { inboxLoader } from "../api/inbox.ts";
import { shownTime } from "../comments/format.ts";

export interface InboxPageProps {
  /** Hears the count of new rows, which the header shows beside Inbox. */
  readonly onFresh: (fresh: number) => void;
  readonly now?: () => number;
  readonly timeZone?: string;
}

const href = (id: string) => `/s/${encodeURIComponent(id)}`;

function Side({ row }: { readonly row: InboxRow }) {
  if (row.new === undefined) return <span>{commentCount(row.comments)}</span>;
  const chip = freshChip(row.new, row.newComments);
  return <span className={`chip ${chip.tone}`}>{chip.text}</span>;
}

function Row({
  row,
  now,
  timeZone,
}: {
  readonly row: InboxRow;
  readonly now: () => number;
  readonly timeZone: string | undefined;
}) {
  const fresh = row.new !== undefined;
  return (
    <li className={fresh ? "item unread" : "item"}>
      {fresh ? (
        <span className="dot" role="img" aria-label={newDotLabel} />
      ) : (
        <span className="dot read" aria-hidden="true" />
      )}
      <div className="item-main">
        <a className="item-title" href={href(row.id)}>
          {row.title}
        </a>
        <div className="item-meta">
          <span className="chip">{formatLabel(row.format)}</span>
          <span>{row.owner}</span>
          {row.team === undefined ? (
            <span>· {sharedWith(undefined)}</span>
          ) : (
            <span>
              · shared with <span className="mono">{sharedWith(row.team)}</span>
            </span>
          )}
          <span>· version {row.version}</span>
          {row.respondsTo.length > 0 && (
            <span>
              · {respondsToText}{" "}
              {row.respondsTo.map((flare, index) => (
                <Fragment key={flare.id}>
                  {index > 0 && ", "}
                  <a href={href(flare.id)}>{flare.title}</a>
                </Fragment>
              ))}
            </span>
          )}
        </div>
      </div>
      <div className="item-side">
        <time dateTime={row.at}>{shownTime(row.at, now(), timeZone)}</time>
        <Side row={row} />
      </div>
    </li>
  );
}

export function InboxPage({ onFresh, now = clockNow, timeZone }: InboxPageProps) {
  const [load] = useState(inboxLoader);
  const inbox = useInbox(load, onFresh);
  const { view } = inbox;
  return (
    <div className="narrow" {...inbox.mainProps}>
      <div className="row between">
        <div className="page-head">
          <h1>{inbox.heading}</h1>
          {view.state === "loading" && <span className="muted status" {...view.statusProps} />}
          {view.state === "listed" && <span className="muted">{view.summary}</span>}
        </div>
        {view.state === "listed" && (
          <div className="row" {...view.filtersProps}>
            {view.filters.map(({ filter, ...props }) => (
              <button
                key={filter}
                className={props["aria-pressed"] ? "chip blue" : "chip"}
                {...props}
              />
            ))}
          </div>
        )}
      </div>
      {view.state === "failed" && (
        <div className={`alert ${view.retryProps ? "amber" : "red"}`} {...view.alertProps}>
          <p>{view.message}</p>
          {view.retryProps && <button className="ghost" {...view.retryProps} />}
        </div>
      )}
      {view.state === "empty" && <p className="muted">{view.message}</p>}
      {view.state === "listed" && (
        <>
          {view.rows.length > 0 ? (
            <ul className="list" {...view.listProps}>
              {view.rows.map((row) => (
                <Row key={row.id} row={row} now={now} timeZone={timeZone} />
              ))}
            </ul>
          ) : (
            <p className="muted">{view.emptyFilter}</p>
          )}
          {view.moreProps && <button className="ghost more" {...view.moreProps} />}
          {view.limitNote !== undefined && <p className="muted note">{view.limitNote}</p>}
          <span className="visually-hidden" {...view.announcementProps} />
        </>
      )}
    </div>
  );
}
