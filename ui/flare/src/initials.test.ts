import { describe, expect, it } from "vitest";
import { initials } from "./initials.ts";

describe("initials", () => {
  it("come from the first two words of the local part, as state 9 of the comments mockup draws them", () => {
    expect(initials("ana.okafor@example.com")).toBe("AO");
    expect(initials("priya.nair@example.com")).toBe("PN");
    expect(initials("ana_okafor@example.com")).toBe("AO");
    expect(initials("x@example.com")).toBe("X");
    expect(initials("élodie.roy@example.com")).toBe("ÉR");
  });

  it("take the first two characters of a one-word local part, digits included", () => {
    expect(initials("bob@example.com")).toBe("BO");
    expect(initials("123@example.org")).toBe("12");
    expect(initials("ana")).toBe("AN");
  });

  it("use a team's name without team:", () => {
    expect(initials("team:release-notes")).toBe("RN");
    expect(initials("team:design")).toBe("DE");
  });

  it("are a question mark when there is no local part", () => {
    expect(initials("@example.com")).toBe("?");
    expect(initials("team:")).toBe("?");
  });
});
