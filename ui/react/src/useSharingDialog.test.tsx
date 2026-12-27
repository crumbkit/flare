import type { GrantOutcome, GrantRequest } from "@flare/headless/sharing/dialog";
import type { GrantEntry, GrantListResult, RevokeBody } from "@flare/headless/sharing/grants";
import type { SuggestionSource } from "@flare/headless/sharing/suggestions";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { type SharingDialogOptions, useSharingDialog } from "./useSharingDialog.ts";

const now = Date.parse("2026-12-14T12:00:00Z");

const entry = (overrides: Partial<GrantEntry>): GrantEntry => ({
  grantee: "ana@example.org",
  kind: "person",
  role: "reader",
  state: "active",
  grantedBy: "alex@example.org",
  created: "2026-11-24T10:00:00Z",
  ...overrides,
});

const choice = { available: true, audience: "example.org", refusal: undefined };

function options(overrides: Partial<SharingDialogOptions> = {}): SharingDialogOptions {
  return {
    title: "Release notes for 0.9",
    identity: "email",
    own: true,
    viewer: "alex@example.org",
    grant: async () => ({ kind: "granted" }),
    loadGrants: async () => ({ kind: "listed", list: { items: [], everyone: choice } }),
    revoke: async () => ({ kind: "revoked" }),
    suggest: async () => ({ recipients: [], teams: [] }),
    forget: async () => true,
    onClose: () => undefined,
    now: () => now,
    ...overrides,
  };
}

/** A sharing dialog built from the binding, with no styling. */
function Dialog({ given }: { readonly given: SharingDialogOptions }) {
  const dialog = useSharingDialog(given);
  const { field, suggestions, everyone, grants } = dialog;
  return (
    <div data-testid="backdrop" {...dialog.backdropProps}>
      <div {...dialog.dialogProps}>
        <h2 {...dialog.titleProps} />
        <p>{dialog.readers}</p>
        <button {...dialog.closeProps} />
        <label htmlFor={field.labelProps.htmlFor}>{field.labelProps.children}</label>
        {field.picks.map((pick) => (
          <span key={pick.name} data-bad={pick.bad}>
            {pick.name}
            <button {...pick.removeProps} />
          </span>
        ))}
        <input {...field.inputProps} />
        {field.hint && <p>{field.hint}</p>}
        {suggestions && (
          <div {...suggestions.listboxProps}>
            {suggestions.groups.map((group) => (
              <div key={group.label ?? "typed"} data-group={group.label ?? "typed"}>
                {group.label && <span>{group.label}</span>}
                {group.options.map((option) => (
                  <div key={option.key} {...option.optionProps}>
                    {option.name} {option.meta}
                    {option.forgetProps && <button {...option.forgetProps} />}
                  </div>
                ))}
              </div>
            ))}
          </div>
        )}
        {dialog.refusal && (
          <div {...dialog.refusal.alertProps}>
            {dialog.refusal.title} {dialog.refusal.code}
          </div>
        )}
        {dialog.noAnswer && (
          <div {...dialog.noAnswer.alertProps}>
            {dialog.noAnswer.title}
            <button {...dialog.noAnswer.retryProps} />
          </div>
        )}
        {everyone.kind === "box" && (
          <label>
            <input {...everyone.inputProps} />
            {everyone.label}
          </label>
        )}
        {everyone.kind === "note" && <p>{everyone.note}</p>}
        <span>{grants.label}</span>
        {grants.retryProps && <button {...grants.retryProps} />}
        <ul {...grants.listProps}>
          {grants.rows.map((row) => (
            <li key={row.key}>
              {row.name} <span {...row.lineProps}>{row.line}</span>
              {row.removeProps && <button {...row.removeProps} />}
              {row.confirmProps && <button {...row.confirmProps} />}
              {row.keepProps && <button {...row.keepProps} />}
            </li>
          ))}
        </ul>
        <button {...dialog.cancelProps} />
        {dialog.shareProps && <button {...dialog.shareProps} />}
        <button type="button" tabIndex={-1} onClick={grants.reload}>
          Reload
        </button>
        <span {...dialog.announcementProps} />
      </div>
    </div>
  );
}

describe("useSharingDialog", () => {
  it("draws artboard 01: a dialog with the field, the everyone box, the owner's row and an inactive Share", async () => {
    render(<Dialog given={options()} />);
    const dialog = screen.getByRole("dialog", { name: 'Share "Release notes for 0.9"' });
    expect(dialog).toHaveAttribute("aria-modal", "true");
    expect(screen.getByText("Only you can read it now.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Add people or teams" })).toHaveAttribute(
      "aria-expanded",
      "false",
    );
    expect(
      await screen.findByRole("checkbox", { name: "Everyone signed in at example.org" }),
    ).not.toBeChecked();
    expect(screen.getByRole("button", { name: "Share" })).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByText(/You have not shared a flare yet/)).toBeInTheDocument();
  });

  it("draws artboard 02: past recipients and teams as options the arrow keys move through", async () => {
    const suggest = vi.fn(
      async (): Promise<SuggestionSource> => ({
        recipients: [
          { person: "ana@example.org", lastShared: "2026-12-12T09:00:00Z", shares: 7 },
          { person: "daniel@example.org", lastShared: "2026-11-23T09:00:00Z", shares: 1 },
        ],
        teams: [{ name: "planning", members: 12, role: "member" }],
      }),
    );
    const user = userEvent.setup();
    render(<Dialog given={options({ suggest })} />);
    const field = screen.getByRole("combobox");
    await user.type(field, "an");
    const list = await screen.findByRole("listbox", { name: "Suggestions" });
    expect(field).toHaveAttribute("aria-expanded", "true");
    const choices = within(list).getAllByRole("option");
    expect(choices.map((each) => each.textContent)).toEqual([
      expect.stringContaining("ana@example.org 7 flares, last 2 days ago"),
      expect.stringContaining("daniel@example.org 1 flare, 3 weeks ago"),
      expect.stringContaining("team:planning 12 members, you are a member"),
      expect.stringContaining('Use "an" as typed'),
    ]);
    expect(field).toHaveAttribute("aria-activedescendant", choices[0]?.id);
    await user.keyboard("{ArrowDown}");
    expect(field).toHaveAttribute("aria-activedescendant", choices[1]?.id);
    await user.keyboard("{Enter}");
    expect(screen.getByRole("button", { name: "Remove daniel@example.org" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Share with 1" })).toHaveAttribute(
      "aria-disabled",
      "false",
    );
  });

  it("forgets a past recipient from its option and changes no grant", async () => {
    const forget = vi.fn(async () => true);
    const revoke = vi.fn(async () => ({ kind: "revoked" as const }));
    const user = userEvent.setup();
    render(
      <Dialog
        given={options({
          forget,
          revoke,
          suggest: async () => ({
            recipients: [
              { person: "ana@example.org", lastShared: "2026-12-12T09:00:00Z", shares: 7 },
            ],
            teams: [],
          }),
        })}
      />,
    );
    await user.type(screen.getByRole("combobox"), "an");
    await user.click(await screen.findByRole("button", { name: "Forget ana@example.org" }));
    expect(forget).toHaveBeenCalledWith("ana@example.org");
    expect(revoke).not.toHaveBeenCalled();
    await waitFor(() => expect(screen.queryByText(/ana@example.org/)).not.toBeInTheDocument());
  });

  it("draws artboard 03: Share sends the people, teams and everyone it counts", async () => {
    const sent: GrantRequest[] = [];
    const grant = async (request: GrantRequest): Promise<GrantOutcome> => {
      sent.push(request);
      return { kind: "granted" };
    };
    const user = userEvent.setup();
    render(<Dialog given={options({ grant })} />);
    await user.type(screen.getByRole("combobox"), "ana@example.org{Enter}team:planning{Enter}");
    await user.click(await screen.findByRole("checkbox"));
    await user.click(screen.getByRole("button", { name: "Share with 2 and everyone" }));
    expect(sent).toEqual([{ with: ["ana@example.org", "team:planning", "everyone"] }]);
    expect(await screen.findByText("Shared with 2 picks and everyone.")).toBeInTheDocument();
  });

  it("draws artboard 04: Remove asks in the row, then removes and says so", async () => {
    const removed: RevokeBody[] = [];
    const user = userEvent.setup();
    render(
      <Dialog
        given={options({
          loadGrants: async (): Promise<GrantListResult> => ({
            kind: "listed",
            list: {
              items: [
                entry({ grantee: "everyone", kind: "everyone", audience: "example.org" }),
                entry({ grantee: "team:planning", kind: "team" }),
                entry({}),
                entry({ grantee: "team:*", kind: "team", grantedBy: "ben@example.org" }),
              ],
              everyone: choice,
            },
          }),
          revoke: async (body) => {
            removed.push(body);
            return { kind: "revoked" };
          },
        })}
      />,
    );
    const list = await screen.findByRole("list", { name: "Who can read it" });
    expect(
      screen.getByText("1 person, 2 teams and everyone at example.org can read it."),
    ).toBeInTheDocument();
    expect(within(list).getByText(/A team you are not in/)).toBeInTheDocument();
    await user.click(within(list).getByRole("button", { name: "Remove ana@example.org" }));
    expect(
      within(list).getByText(/Remove access for ana@example.org\? They can no longer open/),
    ).toBeInTheDocument();
    await user.click(within(list).getByRole("button", { name: "Remove" }));
    expect(
      await within(list).findByText(/Removed. ana@example.org can no longer open this flare./),
    ).toBeInTheDocument();
    expect(removed).toEqual([{ with: ["ana@example.org"] }]);
  });

  it("keeps focus in the dialog after a confirmed Remove, on the row's status line", async () => {
    const onClose = vi.fn();
    const user = userEvent.setup();
    render(
      <Dialog
        given={options({
          onClose,
          loadGrants: async () => ({
            kind: "listed",
            list: { items: [entry({}), entry({ grantee: "ben@example.org" })], everyone: choice },
          }),
        })}
      />,
    );
    const list = await screen.findByRole("list", { name: "Who can read it" });
    await user.click(within(list).getByRole("button", { name: "Remove ana@example.org" }));
    await user.click(within(list).getByRole("button", { name: "Remove" }));
    const line = await within(list).findByText(/Removed. ana@example.org can no longer open/);
    expect(line).toHaveFocus();
    expect(line).toHaveAttribute("tabindex", "-1");
    await user.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("moves focus to the confirming Remove when a row's Remove asks", async () => {
    const user = userEvent.setup();
    render(
      <Dialog
        given={options({
          loadGrants: async () => ({
            kind: "listed",
            list: { items: [entry({})], everyone: choice },
          }),
        })}
      />,
    );
    const list = await screen.findByRole("list", { name: "Who can read it" });
    await user.click(within(list).getByRole("button", { name: "Remove ana@example.org" }));
    expect(within(list).getByRole("button", { name: "Remove" })).toHaveFocus();
  });

  it("describes the confirming Remove with the row's question", async () => {
    const user = userEvent.setup();
    render(
      <Dialog
        given={options({
          loadGrants: async () => ({
            kind: "listed",
            list: { items: [entry({}), entry({ grantee: "ben@example.org" })], everyone: choice },
          }),
        })}
      />,
    );
    const list = await screen.findByRole("list", { name: "Who can read it" });
    await user.click(within(list).getByRole("button", { name: "Remove ana@example.org" }));
    await user.click(within(list).getByRole("button", { name: "Remove ben@example.org" }));
    const confirms = within(list).getAllByRole("button", { name: "Remove" });
    expect(confirms[0]).toHaveAccessibleDescription(
      "Remove access for ana@example.org? They can no longer open this flare.",
    );
    expect(confirms[1]).toHaveAccessibleDescription(
      "Remove access for ben@example.org? They can no longer open this flare.",
    );
  });

  it("moves focus back to the row's Remove when Keep takes the question away", async () => {
    const user = userEvent.setup();
    render(
      <Dialog
        given={options({
          loadGrants: async () => ({
            kind: "listed",
            list: { items: [entry({})], everyone: choice },
          }),
        })}
      />,
    );
    const list = await screen.findByRole("list", { name: "Who can read it" });
    await user.click(within(list).getByRole("button", { name: "Remove ana@example.org" }));
    await user.click(within(list).getByRole("button", { name: "Keep" }));
    expect(within(list).getByRole("button", { name: "Remove ana@example.org" })).toHaveFocus();
  });

  it("moves focus to Done when a Share goes through and its button goes", async () => {
    const user = userEvent.setup();
    render(<Dialog given={options()} />);
    await user.type(screen.getByRole("combobox"), "ana@example.org{Enter}");
    screen.getByRole("button", { name: "Share with 1" }).focus();
    await user.keyboard("{Enter}");
    const done = await screen.findByRole("button", { name: "Done" });
    expect(done).toHaveFocus();
  });

  it("leaves focus alone after a reload when focus is outside the dialog", async () => {
    let items = [entry({}), entry({ grantee: "ben@example.org" })];
    const user = userEvent.setup();
    render(
      <Dialog
        given={options({
          loadGrants: async () => ({ kind: "listed", list: { items, everyone: choice } }),
        })}
      />,
    );
    const list = await screen.findByRole("list", { name: "Who can read it" });
    await user.click(within(list).getByRole("button", { name: "Remove ana@example.org" }));
    await user.click(within(list).getByRole("button", { name: "Remove" }));
    const line = await within(list).findByText(/Removed. ana@example.org/);
    expect(line).toHaveFocus();
    act(() => line.blur());
    items = [entry({ grantee: "ben@example.org" })];
    fireEvent.click(screen.getByRole("button", { name: "Reload" }));
    await waitFor(() => expect(within(list).queryByText(/ana@example.org/)).toBeNull());
    expect(document.body).toHaveFocus();
  });

  it("keeps focus in the dialog when the backdrop is clicked, so Escape still closes it", async () => {
    const onClose = vi.fn();
    const user = userEvent.setup();
    render(<Dialog given={options({ onClose })} />);
    const field = screen.getByRole("combobox", { name: "Add people or teams" });
    await waitFor(() => expect(field).toHaveFocus());
    await user.click(screen.getByTestId("backdrop"));
    expect(field).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("keeps focus in the dialog when the text under its heading is clicked, so Escape still closes it", async () => {
    const onClose = vi.fn();
    const user = userEvent.setup();
    render(<Dialog given={options({ onClose })} />);
    const dialog = screen.getByRole("dialog");
    await waitFor(() => expect(screen.getByRole("combobox")).toHaveFocus());
    await user.click(screen.getByText("Only you can read it now."));
    expect(dialog.contains(document.activeElement)).toBe(true);
    await user.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("moves focus to the next row's Remove when the removed row's line goes", async () => {
    let items = [entry({}), entry({ grantee: "ben@example.org" })];
    const user = userEvent.setup();
    render(
      <Dialog
        given={options({
          loadGrants: async () => ({ kind: "listed", list: { items, everyone: choice } }),
        })}
      />,
    );
    const list = await screen.findByRole("list", { name: "Who can read it" });
    await user.click(within(list).getByRole("button", { name: "Remove ana@example.org" }));
    await user.click(within(list).getByRole("button", { name: "Remove" }));
    expect(await within(list).findByText(/Removed. ana@example.org/)).toHaveFocus();
    items = [entry({ grantee: "ben@example.org" })];
    fireEvent.click(screen.getByRole("button", { name: "Reload" }));
    await waitFor(() => expect(within(list).queryByText(/ana@example.org/)).toBeNull());
    expect(within(list).getByRole("button", { name: "Remove ben@example.org" })).toHaveFocus();
  });

  it("moves focus to the dialog heading when no grant row is left", async () => {
    let items = [entry({})];
    const user = userEvent.setup();
    render(
      <Dialog
        given={options({
          loadGrants: async () => ({ kind: "listed", list: { items, everyone: choice } }),
        })}
      />,
    );
    const list = await screen.findByRole("list", { name: "Who can read it" });
    await user.click(within(list).getByRole("button", { name: "Remove ana@example.org" }));
    await user.click(within(list).getByRole("button", { name: "Remove" }));
    expect(await within(list).findByText(/Removed. ana@example.org/)).toHaveFocus();
    items = [];
    fireEvent.click(screen.getByRole("button", { name: "Reload" }));
    await waitFor(() => expect(within(list).queryByText(/ana@example.org/)).toBeNull());
    expect(screen.getByRole("heading", { name: 'Share "Release notes for 0.9"' })).toHaveFocus();
  });

  it("draws artboard 05: a refused name turns bad and stays, and the box is off under an anyone rule", async () => {
    const user = userEvent.setup();
    render(
      <Dialog
        given={options({
          loadGrants: async () => ({
            kind: "listed",
            list: {
              items: [],
              everyone: {
                available: false,
                audience: undefined,
                refusal: "flare::grants::everyone_unbounded",
              },
            },
          }),
          grant: async () => ({
            kind: "refused",
            code: "flare::recipients::not_an_address",
            recipient: "an",
          }),
        })}
      />,
    );
    expect(await screen.findByRole("checkbox", { name: "Everyone signed in" })).toBeDisabled();
    await user.type(screen.getByRole("combobox"), "ana@example.org{Enter}an{Enter}");
    await user.click(screen.getByRole("button", { name: "Share with 2" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent('"an" is not an email address this Flare knows.');
    expect(alert).toHaveTextContent("flare::recipients::not_an_address");
    expect(screen.getByText("an").closest("[data-bad]")).toHaveAttribute("data-bad", "true");
    expect(screen.getByText("ana@example.org").closest("[data-bad]")).toHaveAttribute(
      "data-bad",
      "false",
    );
  });

  it("draws artboard 05b: a username deployment refuses an address in the username words", async () => {
    const user = userEvent.setup();
    render(
      <Dialog
        given={options({
          identity: "username",
          grant: async () => ({
            kind: "refused",
            code: "flare::recipients::not_a_username",
            recipient: "sam@example.org",
          }),
        })}
      />,
    );
    expect(screen.getByRole("combobox")).toHaveAttribute("placeholder", "Username, or team:name");
    await user.type(screen.getByRole("combobox"), "ana{Enter}sam@example.org{Enter}");
    await user.click(screen.getByRole("button", { name: "Share with 2" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Each name is a username on this deployment.",
    );
  });

  it("draws state 7: a refused team's chip turns bad and the alert names the team", async () => {
    const user = userEvent.setup();
    render(
      <Dialog
        given={options({
          grant: async () => ({
            kind: "refused",
            code: "flare::teams::not_found",
            recipient: "team:desgin",
          }),
        })}
      />,
    );
    await user.type(screen.getByRole("combobox"), "team:design{Enter}team:desgin{Enter}");
    await user.click(screen.getByRole("button", { name: "Share with 2" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent('You are not in a team called "desgin".');
    expect(alert).toHaveTextContent("flare::teams::not_found");
    expect(screen.getByText("team:desgin").closest("[data-bad]")).toHaveAttribute(
      "data-bad",
      "true",
    );
    expect(screen.getByText("team:design").closest("[data-bad]")).toHaveAttribute(
      "data-bad",
      "false",
    );
  });

  it("keeps every pick when Flare does not answer, and Try again sends them again", async () => {
    let outcome: GrantOutcome = { kind: "no-answer" };
    const grant = vi.fn(async () => outcome);
    const user = userEvent.setup();
    render(<Dialog given={options({ grant })} />);
    await user.type(screen.getByRole("combobox"), "ana@example.org{Enter}");
    await user.click(screen.getByRole("button", { name: "Share with 1" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Flare did not answer.");
    outcome = { kind: "granted" };
    await user.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(grant).toHaveBeenCalledTimes(2));
  });

  it("gives an admin no everyone box, and says why", async () => {
    render(
      <Dialog
        given={options({
          own: false,
          loadGrants: async () => ({ kind: "listed", list: { items: [] } }),
        })}
      />,
    );
    expect(
      await screen.findByText("Only the flare's owner can share it with everyone signed in."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  });

  it("closes the suggestions on the first Escape and the dialog on the second", async () => {
    const onClose = vi.fn();
    const user = userEvent.setup();
    render(<Dialog given={options({ onClose })} />);
    await user.type(screen.getByRole("combobox"), "an");
    await screen.findByRole("listbox");
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
    await user.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("keeps Tab inside the dialog", async () => {
    const user = userEvent.setup();
    render(<Dialog given={options()} />);
    await screen.findByRole("checkbox");
    const share = screen.getByRole("button", { name: "Share" });
    act(() => share.focus());
    await user.tab();
    expect(screen.getByRole("button", { name: "Close" })).toHaveFocus();
    await user.tab({ shift: true });
    expect(share).toHaveFocus();
  });

  it("offers Retry when the grant list does not load", async () => {
    let answer: GrantListResult = { kind: "failed" };
    const user = userEvent.setup();
    render(<Dialog given={options({ loadGrants: async () => answer })} />);
    const retry = await screen.findByRole("button", { name: "Retry" });
    answer = { kind: "listed", list: { items: [entry({})] } };
    await user.click(retry);
    expect(await screen.findByText(/ana@example.org/)).toBeInTheDocument();
  });
  it("puts the typed option after the teams, outside the Your teams group", async () => {
    const user = userEvent.setup();
    render(
      <Dialog
        given={options({
          suggest: async () => ({
            recipients: [],
            teams: [{ name: "design", members: 4, role: "owner" }],
          }),
        })}
      />,
    );
    await user.type(screen.getByRole("combobox"), "de");
    await screen.findByText(/team:design/);
    const teams = document.querySelector('[data-group="Your teams"]');
    const typed = document.querySelector('[data-group="typed"]');
    expect(teams).toHaveTextContent("team:design");
    expect(teams).not.toHaveTextContent('Use "de" as typed');
    expect(typed).toHaveTextContent('Use "de" as typed');
  });

  it("shows each team row's member count, as artboard 04 draws it", async () => {
    render(
      <Dialog
        given={options({
          suggest: async () => ({
            recipients: [],
            teams: [{ name: "planning", members: 12, role: "member" }],
          }),
          loadGrants: async () => ({
            kind: "listed",
            list: { items: [entry({ grantee: "team:planning", kind: "team" })], everyone: choice },
          }),
        })}
      />,
    );
    expect(await screen.findByText(/12 members\. Added by you,/)).toBeInTheDocument();
  });

  it("hides the everyone box once an everyone grant exists", async () => {
    render(
      <Dialog
        given={options({
          loadGrants: async () => ({
            kind: "listed",
            list: {
              items: [entry({ grantee: "everyone", kind: "everyone", audience: "example.org" })],
              everyone: choice,
            },
          }),
        })}
      />,
    );
    await screen.findByText("everyone at example.org can read it.", { exact: false });
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  });
});
