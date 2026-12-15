import { describe, expect, it } from "vitest";
import { MAX_SHOWN, type PastRecipient, suggest, type TeamOption } from "./suggestions.ts";

const recipient = (person: string, lastShared: string, shares: number): PastRecipient => ({
  person,
  lastShared,
  shares,
});
const team = (name: string, members = 3): TeamOption => ({ name, members, role: "member" });

describe("suggest", () => {
  const recipients = [
    recipient("daniel@example.org", "2026-11-20T09:00:00Z", 1),
    recipient("ana@example.org", "2026-12-10T09:00:00Z", 7),
    recipient("anton@example.org", "2026-12-10T09:00:00Z", 9),
  ];

  it("ranks people by the most recent share, then by how often", () => {
    const shown = suggest({ query: "an", recipients, teams: [], picked: [], granted: [] });
    expect(shown.people.map((each) => each.person)).toEqual([
      "anton@example.org",
      "ana@example.org",
      "daniel@example.org",
    ]);
  });

  it("matches the query anywhere in a name, in any case", () => {
    const shown = suggest({
      query: "PLAN",
      recipients,
      teams: [team("planning"), team("design")],
      picked: [],
      granted: [],
    });
    expect(shown.teams.map((each) => each.name)).toEqual(["planning"]);
    expect(shown.people).toEqual([]);
  });

  it("leaves out people and teams already picked or already granted", () => {
    const shown = suggest({
      query: "",
      recipients,
      teams: [team("planning"), team("design")],
      picked: ["ana@example.org", "team:design"],
      granted: ["daniel@example.org"],
    });
    expect(shown.people.map((each) => each.person)).toEqual(["anton@example.org"]);
    expect(shown.teams.map((each) => each.name)).toEqual(["planning"]);
  });

  it("shows at most 8 people and 8 teams", () => {
    const many = Array.from({ length: 12 }, (_, index) =>
      recipient(`p${index}@example.org`, "2026-12-01T00:00:00Z", index),
    );
    const teams = Array.from({ length: 12 }, (_, index) => team(`t${index}`));
    const shown = suggest({ query: "", recipients: many, teams, picked: [], granted: [] });
    expect(shown.people).toHaveLength(MAX_SHOWN);
    expect(shown.teams).toHaveLength(MAX_SHOWN);
  });

  it("offers the typed text as typed unless it names a shown person or team exactly", () => {
    const base = { recipients, teams: [team("planning")], picked: [], granted: [] };
    expect(suggest({ ...base, query: "an" }).typed).toBe("an");
    expect(suggest({ ...base, query: "ana@example.org" }).typed).toBeUndefined();
    expect(suggest({ ...base, query: "team:planning" }).typed).toBeUndefined();
    expect(suggest({ ...base, query: " " }).typed).toBeUndefined();
  });
});
