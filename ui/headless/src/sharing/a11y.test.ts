import { describe, expect, it } from "vitest";
import {
  confirmQuestion,
  everyoneLine,
  focusAfterTab,
  readersLine,
  recipientMeta,
  refusalMessage,
  shareLabel,
  teamMeta,
  teamRowLine,
} from "./a11y.ts";

const DAY = 86_400_000;
const now = Date.parse("2026-12-14T12:00:00Z");

describe("the sharing dialog's words", () => {
  it("counts the picks and everyone on the Share button", () => {
    expect(shareLabel(0, false)).toBe("Share");
    expect(shareLabel(1, false)).toBe("Share with 1");
    expect(shareLabel(2, true)).toBe("Share with 2 and everyone");
    expect(shareLabel(0, true)).toBe("Share with everyone");
  });

  it("says how often and when the owner shared with a past recipient", () => {
    expect(recipientMeta(7, new Date(now - 2 * DAY).toISOString(), now)).toBe(
      "7 flares, last 2 days ago",
    );
    expect(recipientMeta(1, new Date(now - 21 * DAY).toISOString(), now)).toBe(
      "1 flare, 3 weeks ago",
    );
    expect(recipientMeta(2, new Date(now - 8 * DAY).toISOString(), now)).toBe(
      "2 flares, last week",
    );
  });

  it("names who can read the flare under its title", () => {
    expect(readersLine({ people: 0, teams: 0, everyone: undefined })).toBe(
      "Only you can read it now.",
    );
    expect(readersLine({ people: 5, teams: 2, everyone: "example.org" })).toBe(
      "5 people, 2 teams and everyone at example.org can read it.",
    );
    expect(readersLine({ people: 1, teams: 1, everyone: undefined })).toBe(
      "1 person and 1 team can read it.",
    );
  });

  it("names the everyone box's audience, and says why it is off", () => {
    expect(everyoneLine({ available: true, audience: "example.org" }).label).toBe(
      "Everyone signed in at example.org",
    );
    const off = everyoneLine({ available: false, audience: undefined });
    expect(off.label).toBe("Everyone signed in");
    expect(off.detail).toMatch(/^Not available here\./);
  });

  it("words each refusal artboard 05 lists, with the refused name", () => {
    expect(refusalMessage("flare::recipients::not_an_address", "an").title).toBe(
      '"an" is not an email address this Flare knows.',
    );
    expect(refusalMessage("flare::recipients::not_a_username", "sam@example.org").title).toBe(
      "Each name is a username on this deployment.",
    );
    expect(refusalMessage("flare::grants::too_many", undefined).title).toBe(
      "This flare already has 256 grants. Remove one to add another.",
    );
  });

  it("names a refused team without team: and says the attempt added nobody, for both team codes", () => {
    for (const code of ["flare::teams::not_found", "flare::teams::not_a_member"]) {
      expect(refusalMessage(code, "team:desgin")).toEqual({
        title: 'You are not in a team called "desgin".',
        detail:
          "This attempt added nobody. Remove the team or correct its name, then press Share again.",
      });
      expect(refusalMessage(code, undefined).title).toBe("You are not in a team with that name.");
    }
  });

  it("asks before it removes a grant", () => {
    expect(confirmQuestion("ana@example.org")).toBe(
      "Remove access for ana@example.org? They can no longer open this flare.",
    );
  });

  it("keeps Tab inside the dialog, wrapping at both ends", () => {
    expect(focusAfterTab(2, 3, false)).toBe(0);
    expect(focusAfterTab(0, 3, true)).toBe(2);
    expect(focusAfterTab(-1, 3, false)).toBe(0);
    expect(focusAfterTab(1, 3, false)).toBe(2);
  });
  it("puts a team's member count before who added it, when the count is known", () => {
    expect(teamRowLine(12, "Added by you, 24 Nov")).toBe("12 members. Added by you, 24 Nov");
    expect(teamRowLine(undefined, "Added by you, 24 Nov")).toBe("Added by you, 24 Nov");
  });

  it("writes a team of 1,000 or more members, and 1,000 or more shares, with a comma", () => {
    expect(teamMeta(1200, "member")).toBe("1,200 members, you are a member");
    expect(teamRowLine(1200, "Added by you, 24 Nov")).toBe("1,200 members. Added by you, 24 Nov");
    expect(recipientMeta(1204, new Date(now - 2 * DAY).toISOString(), now)).toBe(
      "1,204 flares, last 2 days ago",
    );
  });
});
