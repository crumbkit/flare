// The suggestions of the sharing dialog, as artboard 02 of the sharing
// dialog mockup (Q3N6NoyCtCJSARfDHHVPJq, version 1795512509-2db6) draws
// them. Flare has no directory of users, so the people come from the
// owner's own list of past recipients, and the teams from the teams the
// owner belongs to. The merge does no I/O: the app reads both and passes
// them in (BASE-7).

/** A person the owner shared with before. */
export interface PastRecipient {
  /** The person's identifier: an email address or a username. */
  readonly person: string;
  /** When the owner last shared with them, as an RFC 3339 string. */
  readonly lastShared: string;
  /** How many times the owner shared with them. */
  readonly shares: number;
}

/** A team the owner belongs to. */
export interface TeamOption {
  readonly name: string;
  readonly members: number;
  readonly role: "owner" | "member";
}

/** The most people, and the most teams, the list shows. */
export const MAX_SHOWN = 8;

export interface Suggested {
  readonly people: readonly PastRecipient[];
  readonly teams: readonly TeamOption[];
  /** The typed text, offered as typed, when it names no shown person or team exactly. */
  readonly typed?: string;
}

export interface SuggestInput {
  readonly query: string;
  readonly recipients: readonly PastRecipient[];
  readonly teams: readonly TeamOption[];
  /** The names already picked, as the grant request names them. */
  readonly picked: readonly string[];
  /** The grantees the flare already has. */
  readonly granted: readonly string[];
}

/** Most recent first, then most shared. */
function byRecency(left: PastRecipient, right: PastRecipient): number {
  const when = Date.parse(right.lastShared) - Date.parse(left.lastShared);
  return when === 0 ? right.shares - left.shares : when;
}

/** The people and teams that match `query`, without those picked or granted. */
export function suggest(input: SuggestInput): Suggested {
  const query = input.query.trim().toLowerCase();
  const taken = new Set([...input.picked, ...input.granted]);
  const people = input.recipients
    .filter((each) => !taken.has(each.person) && each.person.toLowerCase().includes(query))
    .toSorted(byRecency)
    .slice(0, MAX_SHOWN);
  const teams = input.teams
    .filter((each) => !taken.has(`team:${each.name}`) && `team:${each.name}`.includes(query))
    .slice(0, MAX_SHOWN);
  const exact =
    people.some((each) => each.person.toLowerCase() === query) ||
    teams.some((each) => `team:${each.name}` === query);
  return query === "" || exact ? { people, teams } : { people, teams, typed: input.query.trim() };
}

/** The owner's past recipients that match a query, and the teams the owner belongs to. */
export interface SuggestionSource {
  readonly recipients: readonly PastRecipient[];
  readonly teams: readonly TeamOption[];
}

/**
 * Reads the past recipients whose identifier contains `query`, and the
 * owner's teams. It answers undefined when Flare did not answer, and typing
 * then still works.
 */
export type LoadSuggestions = (query: string) => Promise<SuggestionSource | undefined>;

/** Forgets one past recipient, and answers whether Flare did. It changes no grant. */
export type Forget = (person: string) => Promise<boolean>;
