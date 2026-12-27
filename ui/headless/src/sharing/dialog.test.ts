import { describe, expect, it } from "vitest";
import { type GrantOutcome, type GrantRequest, sharingDialog } from "./dialog.ts";

function dialog(outcome: GrantOutcome, sent: GrantRequest[] = []) {
  return sharingDialog(async (request) => {
    sent.push(request);
    return outcome;
  });
}

describe("sharingDialog", () => {
  it("shares nothing until something is picked", async () => {
    const sent: GrantRequest[] = [];
    const share = dialog({ kind: "granted" }, sent);
    expect(share.canShare()).toBe(false);
    expect(await share.share()).toBe(false);
    expect(sent).toEqual([]);
  });

  it("sends every pick and the everyone box in one request's with, then clears them", async () => {
    const sent: GrantRequest[] = [];
    const share = dialog({ kind: "granted" }, sent);
    share.pick({ kind: "person", person: "ana@example.org" });
    share.pick({ kind: "team", name: "planning" });
    share.setEveryone(true);
    expect(await share.share()).toBe(true);
    expect(sent).toEqual([{ with: ["ana@example.org", "team:planning", "everyone"] }]);
    const state = share.getSnapshot();
    expect(state.picks).toEqual([]);
    expect(state.everyone).toBe(false);
    expect(state.phase).toEqual({ phase: "sent", count: 2, everyone: true });
  });

  it("is sending while the request runs", async () => {
    let settle: (outcome: GrantOutcome) => void = () => undefined;
    const share = sharingDialog(
      () =>
        new Promise<GrantOutcome>((resolve) => {
          settle = resolve;
        }),
    );
    share.pick({ kind: "person", person: "ana@example.org" });
    const done = share.share();
    expect(share.getSnapshot().phase).toEqual({ phase: "sending" });
    expect(share.canShare()).toBe(false);
    settle({ kind: "granted" });
    await done;
  });

  it("keeps every pick and marks the refused name when Flare refuses one", async () => {
    const share = dialog({
      kind: "refused",
      code: "flare::recipients::not_an_address",
      recipient: "an",
    });
    share.pick({ kind: "person", person: "ana@example.org" });
    share.pick({ kind: "typed", text: "an" });
    expect(await share.share()).toBe(false);
    const state = share.getSnapshot();
    expect(state.picks).toHaveLength(2);
    expect(state.phase).toEqual({
      phase: "failed",
      failure: "refused",
      code: "flare::recipients::not_an_address",
      refused: "an",
    });
  });

  it("goes back to editing once the refused name is removed", async () => {
    const share = dialog({
      kind: "refused",
      code: "flare::recipients::not_a_username",
      recipient: "sam@example.org",
    });
    share.pick({ kind: "typed", text: "sam@example.org" });
    await share.share();
    share.unpick("sam@example.org");
    expect(share.getSnapshot().phase).toEqual({ phase: "editing" });
  });

  it("marks the refused team, and nothing when the refusal names no pick", async () => {
    const team = dialog({
      kind: "refused",
      code: "flare::teams::not_found",
      recipient: "team:desgin",
    });
    team.pick({ kind: "team", name: "design" });
    team.pick({ kind: "team", name: "desgin" });
    await team.share();
    expect(team.getSnapshot().phase).toEqual({
      phase: "failed",
      failure: "refused",
      code: "flare::teams::not_found",
      refused: "team:desgin",
    });
    for (const outcome of [
      { kind: "refused", code: "flare::grants::too_many" },
      { kind: "refused", code: "flare::teams::not_found", recipient: "team:other" },
    ] as const) {
      const share = dialog(outcome);
      share.pick({ kind: "team", name: "design" });
      await share.share();
      expect(share.getSnapshot().phase).toEqual({
        phase: "failed",
        failure: "refused",
        code: outcome.code,
      });
    }
  });

  it("keeps every pick when Flare does not answer, and Try again sends them again", async () => {
    let outcome: GrantOutcome = { kind: "no-answer" };
    const sent: GrantRequest[] = [];
    const share = sharingDialog(async (request) => {
      sent.push(request);
      return outcome;
    });
    share.pick({ kind: "person", person: "ana@example.org" });
    await share.share();
    expect(share.getSnapshot().phase).toEqual({ phase: "failed", failure: "no-answer" });
    expect(share.getSnapshot().picks).toHaveLength(1);
    outcome = { kind: "granted" };
    expect(await share.share()).toBe(true);
    expect(sent).toHaveLength(2);
  });

  it("refuses the everyone box when the deployment offers no everyone grant", () => {
    const share = dialog({ kind: "granted" });
    share.offerEveryone(false);
    share.setEveryone(true);
    expect(share.getSnapshot().everyone).toBe(false);
  });
});
