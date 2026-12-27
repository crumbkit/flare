// The words of the sharing dialog, as artboards 01 to 06 of the sharing
// dialog mockup (Q3N6NoyCtCJSARfDHHVPJq, version 1795512509-2db6) and
// artboard 05b of its copy (QcF7oxYSfkEcqzZUgvxNE3) write them, and the
// focus rule that keeps Tab inside the dialog. Each binding gives these
// strings to the labels, live regions and buttons it renders, so every
// front end says the same thing.
import type { IdentityKind } from "./picks.ts";

export const fieldLabel = "Add people or teams";
export const peopleGroup = "People you shared with";
export const teamsGroup = "Your teams";
export const suggestionsLabel = "Suggestions";
export const grantsLabel = "Who can read it";
export const forgetText = "Forget";
export const removeText = "Remove";
export const keepText = "Keep";
export const retryText = "Retry";
export const tryAgainText = "Try again";
export const cancelText = "Cancel";
export const doneText = "Done";
export const closeLabel = "Close";
export const copyText = "Copy link";
export const copiedText = "Link copied";
export const youText = "You";
export const hiddenTeamText = "A team you are not in";
export const typedMeta = "Flare checks it when you press Share";
export const loadingText = "Loading who can read it";
export const removeFailedText = "Flare did not remove this grant. Try again.";
export const forgetFailedText = "Flare did not forget this suggestion. Try again.";
export const noAnswerTitle = "Flare did not answer.";
export const noAnswerDetail =
  "Your picks are kept. Nothing may have been shared, or some of it may have been.";
export const adminEveryoneNote = "Only the flare's owner can share it with everyone signed in.";

const ROLES = { owner: "Owner", admin: "Admin", reader: "Reader" } as const;

/** A grant's role, as the row's tag shows it. */
export function roleLabel(role: keyof typeof ROLES): string {
  return ROLES[role];
}

function plural(count: number, one: string, many: string): string {
  return `${count} ${count === 1 ? one : many}`;
}

/** The dialog's title. */
export function dialogTitle(title: string): string {
  return `Share "${title}"`;
}

/** The field's placeholder before anything is picked, and after. */
export function placeholder(identity: IdentityKind, picked: boolean): string {
  if (picked) return "Add more";
  return identity === "email" ? "Email address, or team:name" : "Username, or team:name";
}

/** The hint under the field when the owner has never shared, so nothing is suggested. */
export function firstShareHint(identity: IdentityKind): string {
  const what = identity === "email" ? "an email address" : "a username";
  return `You have not shared a flare yet, so there is nobody to suggest. Type ${what}. People you share with will be suggested next time.`;
}

/** The typed option of the suggestions. */
export function typedOption(text: string): string {
  return `Use "${text}" as typed`;
}

const DAY = 86_400_000;

/** How long ago `then` was, at `now`, in words, such as "2 days ago" or "last week". */
function ago(then: number, now: number): string {
  const days = Math.max(0, Math.floor((now - then) / DAY));
  if (days === 0) return "today";
  if (days === 1) return "yesterday";
  if (days < 7) return `${days} days ago`;
  if (days < 14) return "last week";
  if (days < 60) return `${Math.floor(days / 7)} weeks ago`;
  return `${Math.floor(days / 30)} months ago`;
}

/** A past recipient's line, such as "7 flares, last 2 days ago". */
export function recipientMeta(shares: number, lastShared: string, now: number): string {
  const when = ago(Date.parse(lastShared), now);
  const last = shares > 1 && when !== "last week" ? `last ${when}` : when;
  return `${plural(shares, "flare", "flares")}, ${last}`;
}

/** A team's line in the suggestions, such as "12 members, you are a member". */
export function teamMeta(members: number, role: "owner" | "member"): string {
  return `${plural(members, "member", "members")}, ${role === "owner" ? "you own it" : "you are a member"}`;
}

/** The line under the title: who can read the flare besides its owner. */
export function readersLine(counts: {
  readonly people: number;
  readonly teams: number;
  readonly everyone: string | undefined;
}): string {
  const parts = [
    ...(counts.people > 0 ? [plural(counts.people, "person", "people")] : []),
    ...(counts.teams > 0 ? [plural(counts.teams, "team", "teams")] : []),
    ...(counts.everyone === undefined ? [] : [everyoneName(counts.everyone)]),
  ];
  if (parts.length === 0) return "Only you can read it now.";
  const last = parts.pop();
  const list = parts.length === 0 ? last : `${parts.join(", ")} and ${last}`;
  return `${list} can read it.`;
}

/** Everyone under `audience`, as a sentence names it. */
function everyoneName(audience: string): string {
  if (audience === "admitted") return "everyone this Flare admits";
  if (audience === "signed-in") return "everyone signed in";
  return `everyone at ${audience}`;
}

/** The label of an everyone grant's row, or of the everyone box. */
export function everyoneLabel(audience: string | undefined): string {
  if (audience === undefined || audience === "signed-in") return "Everyone signed in";
  if (audience === "admitted") return "Everyone this Flare admits";
  return `Everyone signed in at ${audience}`;
}

/** The everyone box's label and the line under it, ticked or not, or why it is off. */
export function everyoneLine(
  choice: { readonly available: boolean; readonly audience: string | undefined },
  ticked = false,
): { readonly label: string; readonly detail: string } {
  if (!choice.available) {
    return {
      label: "Everyone signed in",
      detail:
        "Not available here. This Flare lets anyone with an account sign in, so sharing with everyone would open the flare to anyone on the internet. Add people or a team.",
    };
  }
  const audience = choice.audience;
  const who =
    audience === undefined || audience === "signed-in" || audience === "admitted"
      ? "Anyone who can sign in to this Flare"
      : `Anyone who signs in to this Flare with an ${audience} address`;
  const unlisted = ticked ? " It does not appear in their list of flares shared with them." : "";
  return { label: everyoneLabel(audience), detail: `${who} can open it from its link.${unlisted}` };
}

/** The Share button's label, counting the picks and everyone. */
export function shareLabel(picks: number, everyone: boolean): string {
  if (picks === 0) return everyone ? "Share with everyone" : "Share";
  return everyone ? `Share with ${picks} and everyone` : `Share with ${picks}`;
}

/** What the live region says after a Share. */
export function sharedAnnouncement(picks: number, everyone: boolean): string {
  if (picks === 0) return "Shared with everyone.";
  const people = plural(picks, "pick", "picks");
  return everyone ? `Shared with ${people} and everyone.` : `Shared with ${people}.`;
}

/** Who added a grant, and when, such as "Added by you, 24 Nov". */
export function addedLine(grantedBy: string, viewer: string, when: string): string {
  return `Added by ${grantedBy === viewer ? "you" : grantedBy}, ${when}`;
}

/** A team grant's line, such as "12 members. Added by you, 24 Nov", when its member count is known. */
export function teamRowLine(members: number | undefined, added: string): string {
  return members === undefined ? added : `${plural(members, "member", "members")}. ${added}`;
}

/** The row's question before it removes a grant. */
export function confirmQuestion(name: string): string {
  return `Remove access for ${name}? They can no longer open this flare.`;
}

/** The row's line once its grant is removed. */
export function removedLine(name: string): string {
  return `Removed. ${name} can no longer open this flare.`;
}

/** The title and the line under it for a refusal with `code`, naming `refused` when known. */
export function refusalMessage(
  code: string,
  refused: string | undefined,
): { readonly title: string; readonly detail: string } {
  const nothing = "Nothing was shared yet.";
  switch (code) {
    case "flare::recipients::not_an_address":
      return {
        title: `"${refused ?? "A name"}" is not an email address this Flare knows.`,
        detail: `Type the full address, such as ana@example.org. ${nothing}`,
      };
    case "flare::recipients::not_a_username":
      return {
        title: "Each name is a username on this deployment.",
        detail: `Name each recipient by username, such as ana. ${nothing}`,
      };
    case "flare::teams::not_found":
    case "flare::teams::not_a_member":
      return {
        title:
          refused === undefined
            ? "You are not in a team with that name."
            : `You are not in a team called "${refused.replace(/^team:/, "")}".`,
        detail:
          "This attempt added nobody. Remove the team or correct its name, then press Share again.",
      };
    case "flare::grants::too_many":
      return {
        title: "This flare already has 256 grants. Remove one to add another.",
        detail: nothing,
      };
    case "flare::grants::everyone_unbounded":
      return {
        title: "This Flare cannot share a flare with everyone.",
        detail: `It lets anyone with an account sign in. Add people or a team. ${nothing}`,
      };
    case "flare::recipients::unavailable":
    case "flare::teams::unavailable":
    case "flare::store::unavailable":
      return {
        title: "Flare cannot check access right now. Try again in a minute.",
        detail: nothing,
      };
    default:
      return { title: "Flare refused this share.", detail: nothing };
  }
}

/**
 * The index of the control that Tab, or Shift+Tab when `backwards`, moves
 * focus to among `count` controls, from the one at `current`, wrapping at
 * both ends so focus stays inside the dialog. A `current` of -1 means focus
 * is outside them.
 */
export function focusAfterTab(current: number, count: number, backwards: boolean): number {
  if (count === 0) return -1;
  if (current < 0) return backwards ? count - 1 : 0;
  return (current + (backwards ? count - 1 : 1)) % count;
}
