// The picks of the sharing dialog, as artboards 02, 03 and 05 of the sharing
// dialog mockup (Q3N6NoyCtCJSARfDHHVPJq, version 1795512509-2db6) draw
// them: a person, a team or text the owner typed. Text that is not of the
// deployment's kind of identifier stays as typed, and the server's
// `Recipients` resolves it or refuses it when the owner presses Share.

/** How a deployment names people: by email address or by directory username. */
export type IdentityKind = "email" | "username";

export type Pick =
  | { readonly kind: "person"; readonly person: string }
  | { readonly kind: "team"; readonly name: string }
  | { readonly kind: "typed"; readonly text: string };

/** The most picks one Share sends. */
export const MAX_PICKS = 64;

const TEAM = "team:";
const ADDRESS = /^[^\s@]+@[^\s@]+$/;
const USERNAME = /^[A-Za-z0-9._-]+$/;

/** The pick that `text` names on a deployment of `identity`, or none for blank text. */
export function pickOf(text: string, identity: IdentityKind): Pick | undefined {
  const trimmed = text.trim();
  if (trimmed === "") return undefined;
  if (trimmed.startsWith(TEAM) && trimmed.length > TEAM.length) {
    return { kind: "team", name: trimmed.slice(TEAM.length) };
  }
  const shape = identity === "email" ? ADDRESS : USERNAME;
  return shape.test(trimmed)
    ? { kind: "person", person: trimmed }
    : { kind: "typed", text: trimmed };
}

/** The pick as the grant request's `with` names it. */
export function wireName(pick: Pick): string {
  switch (pick.kind) {
    case "person":
      return pick.person;
    case "team":
      return `${TEAM}${pick.name}`;
    case "typed":
      return pick.text;
  }
}

/** `picks` with `pick` added, or `picks` itself when it holds the pick or 64 picks. */
export function addPick(picks: readonly Pick[], pick: Pick): readonly Pick[] {
  const name = wireName(pick);
  if (picks.length >= MAX_PICKS || picks.some((each) => wireName(each) === name)) return picks;
  return [...picks, pick];
}

/** `picks` without the pick that `name` names. */
export function removePick(picks: readonly Pick[], name: string): readonly Pick[] {
  return picks.filter((each) => wireName(each) !== name);
}
