// The initials of a person or a team, as state 9 of the comments mockup
// draws them: one rule for the comment cards and every avatar of the
// sharing dialog.

/** The prefix of an identifier that names a team. */
const TEAM = "team:";

/**
 * Up to two capital letters for `identifier`: the first letters of the first
 * two words of its local part, or the first two characters of a one-word
 * local part. A team's initials come from its name without `team:`.
 * flare-server's reading.rs gives the owner's initials by the same rule.
 */
export function initials(identifier: string): string {
  const name = identifier.startsWith(TEAM) ? identifier.slice(TEAM.length) : identifier;
  const local = name.split("@")[0] ?? "";
  const words = local.split(/[._+-]/).filter((word) => word !== "");
  const [first, second] = words;
  if (first === undefined) return "?";
  const letters = second === undefined ? [...first].slice(0, 2) : [first[0], second[0]];
  return letters.join("").toUpperCase();
}
