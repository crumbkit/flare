import { describe, expect, it } from "vitest";
import { addPick, MAX_PICKS, pickOf, removePick, wireName } from "./picks.ts";

describe("pickOf", () => {
  it("reads an email address as a person on an email deployment", () => {
    expect(pickOf(" ana@example.org ", "email")).toEqual({
      kind: "person",
      person: "ana@example.org",
    });
  });

  it("reads team:name as a team on either kind of deployment", () => {
    expect(pickOf("team:planning", "email")).toEqual({ kind: "team", name: "planning" });
    expect(pickOf("team:planning", "username")).toEqual({ kind: "team", name: "planning" });
  });

  it("reads a username as a person on a username deployment", () => {
    expect(pickOf("ana", "username")).toEqual({ kind: "person", person: "ana" });
  });

  it("keeps text that is not of the deployment's kind as typed, for the server to resolve", () => {
    expect(pickOf("an", "email")).toEqual({ kind: "typed", text: "an" });
    expect(pickOf("sam@example.org", "username")).toEqual({
      kind: "typed",
      text: "sam@example.org",
    });
  });

  it("reads nothing from blank text", () => {
    expect(pickOf("   ", "email")).toBeUndefined();
  });
});

describe("wireName", () => {
  it("names a person, a team and typed text as the grant request's with names them", () => {
    expect(wireName({ kind: "person", person: "ana@example.org" })).toBe("ana@example.org");
    expect(wireName({ kind: "team", name: "planning" })).toBe("team:planning");
    expect(wireName({ kind: "typed", text: "an" })).toBe("an");
  });
});

describe("addPick and removePick", () => {
  it("adds a pick once, however often it is picked", () => {
    const one = addPick([], { kind: "person", person: "ana@example.org" });
    expect(addPick(one, { kind: "person", person: "ana@example.org" })).toBe(one);
  });

  it("refuses a pick past the 64 a Share takes", () => {
    let picks = addPick([], { kind: "person", person: "p0" });
    for (let index = 1; index < MAX_PICKS; index += 1) {
      picks = addPick(picks, { kind: "person", person: `p${index}` });
    }
    expect(picks).toHaveLength(MAX_PICKS);
    expect(addPick(picks, { kind: "person", person: "one-more" })).toBe(picks);
  });

  it("removes the pick that the name names", () => {
    const picks = addPick(addPick([], { kind: "team", name: "planning" }), {
      kind: "person",
      person: "ana@example.org",
    });
    expect(removePick(picks, "team:planning")).toEqual([
      { kind: "person", person: "ana@example.org" },
    ]);
  });
});
