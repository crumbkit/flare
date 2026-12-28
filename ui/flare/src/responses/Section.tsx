// The responses section between a shared page and its comments, as artboard
// 04 of Flare mockup v2 (Dra1jx7KZfqQRZJ4AfUowd, version 1795398722-d0da)
// draws it: the heading with the count of shares that respond, a list of
// the responses the reader can open, newest first, Show more for the next
// page, and the command that responds to this page with a Copy button.
import { copyText as copyToClipboard } from "@crumbkit/web/clipboard";
import { after, now as clockNow } from "@crumbkit/web/clock";
import {
  alsoText,
  cliLabel,
  commandFor,
  commentCount,
  copiedText,
  copyFailedText,
  copyText,
  formatLabel,
  versionLabel,
} from "@flare/headless/responses/a11y";
import type { ResponseRow } from "@flare/headless/responses/list";
import { useResponses } from "@flare/react/useResponses";
import { Fragment, useEffect, useState } from "react";
import { responsesLoader } from "../api/responses.ts";
import { shownTime } from "../comments/format.ts";

const HEADING = "responses-heading";

/** How long the Copy button says Copied. */
const COPIED_FOR_MS = 1500;

export interface ResponsesProps {
  /** The share whose responses the section lists. */
  readonly flare: string;
  /** Hides the section's element when the reader sees no response. */
  readonly onHidden: () => void;
  readonly now?: () => number;
  readonly timeZone?: string;
}

function Row({
  row,
  now,
  timeZone,
}: {
  readonly row: ResponseRow;
  readonly now: () => number;
  readonly timeZone: string | undefined;
}) {
  return (
    <li className="item">
      <div className="item-main">
        <a className="item-title" href={`/s/${encodeURIComponent(row.id)}`}>
          {row.title}
        </a>
        <div className="item-meta">
          <span className="chip">{formatLabel(row.format)}</span>
          <span>{row.owner}</span>
          <span>· {versionLabel(row.version)}</span>
          {row.also.length > 0 && (
            <span>
              · {alsoText}{" "}
              {row.also.map((flare, index) => (
                <Fragment key={flare.id}>
                  {index > 0 && ", "}
                  <a href={`/s/${encodeURIComponent(flare.id)}`}>{flare.title}</a>
                </Fragment>
              ))}
            </span>
          )}
        </div>
      </div>
      <div className="item-side">
        <time dateTime={row.at}>{shownTime(row.at, now(), timeZone)}</time>
        <span>{commentCount(row.comments)}</span>
      </div>
    </li>
  );
}

/** The command that responds to `flare`, with a Copy button. */
function Command({ flare }: { readonly flare: string }) {
  const command = commandFor(flare);
  const [label, setLabel] = useState(copyText);
  const copy = () => {
    copyToClipboard(command).then(
      () => {
        setLabel(copiedText);
        after(COPIED_FOR_MS, () => setLabel(copyText));
      },
      () => setLabel(copyFailedText),
    );
  };
  return (
    <>
      <div className="lab">{cliLabel}</div>
      <div className="code">
        <div className="code-head">
          <span className="mono">shell</span>
          <button className="text-btn" type="button" onClick={copy}>
            {label}
          </button>
        </div>
        <pre>
          <code>{command}</code>
        </pre>
      </div>
    </>
  );
}

export function ResponsesSection({ flare, onHidden, now = clockNow, timeZone }: ResponsesProps) {
  const [load] = useState(() => responsesLoader(flare));
  const responses = useResponses(load, HEADING);
  const { view } = responses;
  const hidden = view.state === "hidden";
  useEffect(() => {
    if (hidden) onHidden();
  }, [hidden, onHidden]);
  if (hidden) return null;
  return (
    <div className="thread" {...responses.sectionProps}>
      <div className="section-head">
        <h2 id={HEADING}>{responses.heading}</h2>
        {view.state === "loading" && <span className="status" {...view.statusProps} />}
        {view.state === "listed" && <span className="muted">{view.summary}</span>}
      </div>
      {view.state === "failed" && (
        <div className={`alert ${view.retryProps ? "amber" : "red"}`} {...view.alertProps}>
          <p>{view.message}</p>
          {view.retryProps && <button className="ghost" {...view.retryProps} />}
        </div>
      )}
      {view.state === "listed" && (
        <>
          {view.rows.length > 0 && (
            <ul className="list" {...view.listProps}>
              {view.rows.map((row) => (
                <Row key={row.id} row={row} now={now} timeZone={timeZone} />
              ))}
            </ul>
          )}
          {view.moreFailed !== undefined && (
            <div className="alert amber" role="alert">
              <p>{view.moreFailed}</p>
            </div>
          )}
          {view.moreProps && <button className="ghost more" {...view.moreProps} />}
          <span className="visually-hidden" {...view.announcementProps} />
        </>
      )}
      <Command flare={flare} />
    </div>
  );
}
