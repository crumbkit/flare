// The styled sharing dialog, as artboards 01 to 06 of the sharing dialog
// mockup (Q3N6NoyCtCJSARfDHHVPJq, version 1795512509-2db6) and artboard 05b
// of its copy (QcF7oxYSfkEcqzZUgvxNE3) draw it. Every word, state and
// handler comes from useSharingDialog; this file only lays them out with
// the class names of the server's stylesheet. On a narrow screen the
// stylesheet turns the dialog into a full-screen sheet.
import { copiedText, copyText, roleLabel, youText } from "@flare/headless/sharing/a11y";
import { type GrantRow, HIDDEN_TEAM } from "@flare/headless/sharing/grants";
import { type SharingDialogOptions, useSharingDialog } from "@flare/react/useSharingDialog";
import { useState } from "react";
import { writeClipboard } from "../clipboard.ts";
import { now as clockNow } from "../clock.ts";
import type { ShareButtonProps } from "./ShareButton.tsx";

/** The class names that are not false, joined by spaces. */
function classes(...names: readonly (string | false)[]): string {
  return names.filter(Boolean).join(" ");
}

/** Up to two letters for an avatar, such as AN for ana@example.org. */
function initials(name: string): string {
  const letters = name.replace(/^team:/, "").replace(/[^A-Za-z]/g, "");
  return letters.slice(0, 2).toUpperCase() || "?";
}

/** The avatar text of a grant's row: ALL for everyone, ? for a team the caller is not in. */
function avatar(row: GrantRow): string {
  if (row.kind === "everyone") return "ALL";
  if (row.grantee === HIDDEN_TEAM) return "?";
  return initials(row.grantee);
}

/** `name` with the first match of `query` marked. */
function Marked({ name, query }: { readonly name: string; readonly query: string }) {
  const at = query === "" ? -1 : name.toLowerCase().indexOf(query.toLowerCase());
  if (at < 0) return <>{name}</>;
  return (
    <>
      {name.slice(0, at)}
      <mark>{name.slice(at, at + query.length)}</mark>
      {name.slice(at + query.length)}
    </>
  );
}

/** The most characters of a flare's id the shown link keeps. */
const SHOWN_ID = 8;

/**
 * The link as the footer shows it: without its scheme, and with a flare id
 * longer than 8 characters cut to 8 and an ellipsis, so Copy link stays on
 * one line. Copy link copies the whole link.
 */
function shownLink(link: string): string {
  const bare = link.replace(/^https?:\/\//, "");
  const at = bare.lastIndexOf("/");
  const id = bare.slice(at + 1);
  return id.length > SHOWN_ID ? `${bare.slice(0, at + 1)}${id.slice(0, SHOWN_ID)}…` : bare;
}

function CopyLink({ link }: { readonly link: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="link">
      <code title={link}>{shownLink(link)}</code>
      <button
        type="button"
        className="text-btn"
        onClick={() => {
          void writeClipboard(link).then(() => setCopied(true));
        }}
      >
        {copied ? copiedText : copyText}
      </button>
    </div>
  );
}

export function SharingDialog(
  props: ShareButtonProps & { readonly onClose: SharingDialogOptions["onClose"] },
) {
  const { api, onClose, now } = props;
  const dialog = useSharingDialog({
    title: props.title,
    identity: props.identity,
    own: props.own,
    viewer: props.viewer,
    onClose,
    ...api,
    now: now ?? clockNow,
  });
  const { field, suggestions, everyone, grants, refusal, noAnswer } = dialog;
  const link = `${props.origin}/s/${encodeURIComponent(props.flare)}`;
  return (
    <div className="stage" {...dialog.backdropProps}>
      <div className="dlg" {...dialog.dialogProps}>
        <div className="dlg-head">
          <div>
            <h3 {...dialog.titleProps} />
            <p>{dialog.readers}</p>
          </div>
          <button className="x" {...dialog.closeProps} />
        </div>
        <div className="dlg-body">
          <label className="lab" htmlFor={field.labelProps.htmlFor}>
            {field.labelProps.children}
          </label>
          <div className="field">
            {field.picks.map((pick) => (
              <span
                key={pick.name}
                className={classes("pick", pick.kind === "team" && "team", pick.bad && "bad")}
                {...pick.chipProps}
              >
                <span className="t">{pick.name}</span>
                <button {...pick.removeProps} />
              </span>
            ))}
            <input {...field.inputProps} />
          </div>
          {suggestions && (
            <div className="lb" {...suggestions.listboxProps}>
              {suggestions.groups.map((group) => [
                group.label === undefined ? null : (
                  <div key={group.label} className="lb-group" role="presentation">
                    {group.label}
                  </div>
                ),
                ...group.options.map((option) => (
                  <div
                    key={option.key}
                    className={option.active ? "opt on" : "opt"}
                    {...option.optionProps}
                  >
                    <span className={option.kind === "team" ? "av team" : "av"}>
                      {option.kind === "typed" ? "@" : initials(option.name)}
                    </span>
                    <span className="main">
                      <span className="name">
                        {option.kind === "typed" ? (
                          option.name
                        ) : (
                          <Marked name={option.name} query={suggestions.query} />
                        )}
                      </span>
                      <span className="meta">{option.meta}</span>
                    </span>
                    {option.forgetProps ? (
                      <button className="forget" {...option.forgetProps} />
                    ) : (
                      <span />
                    )}
                  </div>
                )),
              ])}
            </div>
          )}
          {field.hint && <p className="hint">{field.hint}</p>}
          {refusal && (
            <div className="alert" {...refusal.alertProps}>
              <b>{refusal.title}</b>
              <span>{refusal.detail}</span>
              <code>{refusal.code}</code>
            </div>
          )}
          {everyone.kind === "box" && (
            <div className={everyone.off ? "every off" : "every"}>
              <input {...everyone.inputProps} />
              <label className="t" htmlFor={everyone.inputProps.id}>
                {everyone.label}
              </label>
              <span className="s">{everyone.detail}</span>
            </div>
          )}
          {everyone.kind === "note" && <p className="hint">{everyone.note}</p>}
          {noAnswer && (
            <div className="alert" {...noAnswer.alertProps}>
              <b>{noAnswer.title}</b>
              <span>{noAnswer.detail}</span>
              <div className="row">
                <button className="ghost sm" {...noAnswer.retryProps} />
              </div>
            </div>
          )}
          <div className="lab">{grants.label}</div>
          {grants.loadingText && <p className="hint">{grants.loadingText}</p>}
          {grants.retryProps && (
            <div className="alert" role="alert">
              <span>{grants.label}</span>
              <div className="row">
                <button className="ghost sm" {...grants.retryProps} />
              </div>
            </div>
          )}
          <ul className="grants" {...grants.listProps}>
            {props.own && (
              <li className="g">
                <span className="av">{initials(props.viewer)}</span>
                <div className="main">
                  <span className="name">{youText}</span>
                  <span className="meta">{props.viewer}</span>
                </div>
                <div className="side">
                  <span className="role">{roleLabel("owner")}</span>
                </div>
              </li>
            )}
            {grants.rows.map((row) => (
              <li
                key={row.key}
                className={classes(
                  "g",
                  (row.removal === "confirming" || row.removal === "removing") && "confirm",
                  row.removal === "removed" && "gone",
                  row.row.state === "dormant" && "dormant",
                )}
              >
                <span
                  className={classes(
                    "av",
                    row.row.kind === "team" && "team",
                    row.row.kind === "everyone" && "all",
                  )}
                >
                  {avatar(row.row)}
                </span>
                <div className="main">
                  <span className="name">{row.name}</span>
                  <span
                    className={row.removal === "removed" ? "meta live" : "meta"}
                    {...row.lineProps}
                  >
                    {row.line}
                  </span>
                </div>
                <div className="side">
                  {row.removal !== "removed" && !row.confirmProps && (
                    <span className="role">{row.role}</span>
                  )}
                  {row.removeProps && <button className="ghost sm" {...row.removeProps} />}
                  {row.confirmProps && <button className="btn danger sm" {...row.confirmProps} />}
                  {row.keepProps && <button className="ghost sm" {...row.keepProps} />}
                </div>
              </li>
            ))}
          </ul>
        </div>
        <div className="dlg-foot">
          <CopyLink link={link} />
          <div className="row">
            <button className="ghost" {...dialog.cancelProps} />
            {dialog.shareProps && <button className="btn" {...dialog.shareProps} />}
          </div>
        </div>
        <span className="visually-hidden" {...dialog.announcementProps} />
      </div>
    </div>
  );
}
