import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ShareButton, type SharingApi } from "./ShareButton.tsx";

const now = Date.parse("2026-12-14T12:00:00Z");

function api(overrides: Partial<SharingApi> = {}): SharingApi {
  return {
    grant: async () => ({ kind: "granted" }),
    loadGrants: async () => ({
      kind: "listed",
      list: {
        items: [],
        everyone: { available: true, audience: "example.org", refusal: undefined },
      },
    }),
    revoke: async () => ({ kind: "revoked" }),
    suggest: async () => ({
      recipients: [{ person: "ana@example.org", lastShared: "2026-12-12T09:00:00Z", shares: 7 }],
      teams: [],
    }),
    forget: async () => true,
    ...overrides,
  };
}

function share(overrides: Partial<SharingApi> = {}, own = true) {
  return render(
    <ShareButton
      flare="3f9c0a17"
      title="Release notes for 0.9"
      own={own}
      identity="email"
      viewer="alex@example.org"
      origin="https://flare.example.org"
      api={api(overrides)}
      now={() => now}
    />,
  );
}

describe("ShareButton", () => {
  it("opens the sharing dialog with its field focused, and Escape returns focus to Share", async () => {
    const user = userEvent.setup();
    share();
    const button = screen.getByRole("button", { name: "Share" });
    await user.click(button);
    const dialog = screen.getByRole("dialog", { name: 'Share "Release notes for 0.9"' });
    expect(within(dialog).getByRole("combobox", { name: "Add people or teams" })).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(button).toHaveFocus();
  });

  it("draws the owner's own row and the flare's link with Copy link", async () => {
    const user = userEvent.setup();
    share();
    await user.click(screen.getByRole("button", { name: "Share" }));
    const dialog = screen.getByRole("dialog");
    const list = await within(dialog).findByRole("list", { name: "Who can read it" });
    expect(within(list).getByText("You")).toBeInTheDocument();
    expect(within(list).getByText("Owner")).toBeInTheDocument();
    expect(within(dialog).getByText("flare.example.org/s/3f9c0a17")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Copy link" })).toBeInTheDocument();
  });

  it("marks the typed text inside each suggestion, and picks one as a chip", async () => {
    const user = userEvent.setup();
    share();
    await user.click(screen.getByRole("button", { name: "Share" }));
    await user.keyboard("an");
    const option = await screen.findByRole("option", { name: /ana@example.org/ });
    expect(option.querySelector("mark")?.textContent).toBe("an");
    await user.click(option);
    expect(screen.getByRole("button", { name: "Remove ana@example.org" })).toBeInTheDocument();
  });

  it("shows a refusal under the field with its code, and marks the refused chip", async () => {
    const user = userEvent.setup();
    share({
      suggest: async () => ({ recipients: [], teams: [] }),
      grant: async () => ({
        kind: "refused",
        code: "flare::teams::not_found",
        recipient: "team:desgin",
      }),
    });
    await user.click(screen.getByRole("button", { name: "Share" }));
    await user.keyboard("team:design{Enter}team:desgin{Enter}");
    await user.click(screen.getByRole("button", { name: "Share with 2" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent('You are not in a team called "desgin".');
    expect(alert).toHaveTextContent("flare::teams::not_found");
    const chip = screen.getByText("team:desgin", { selector: ".t" }).closest(".pick");
    expect(chip).toHaveClass("bad");
    expect(chip).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByText("team:design", { selector: ".t" }).closest(".pick")).not.toHaveClass(
      "bad",
    );
  });

  it("draws each avatar by the comments' initials rule", async () => {
    const user = userEvent.setup();
    share({
      suggest: async () => ({
        recipients: [
          { person: "ana.okafor@example.org", lastShared: "2026-12-12T09:00:00Z", shares: 7 },
          { person: "123@example.org", lastShared: "2026-12-11T09:00:00Z", shares: 1 },
        ],
        teams: [{ name: "release-notes", role: "member", members: 4 }],
      }),
    });
    await user.click(screen.getByRole("button", { name: "Share" }));
    await user.keyboard("e");
    const avatar = async (name: RegExp) =>
      (await screen.findByRole("option", { name })).querySelector(".av")?.textContent;
    expect(await avatar(/ana\.okafor@example\.org/)).toBe("AO");
    expect(await avatar(/123@example\.org/)).toBe("12");
    expect(await avatar(/release-notes/)).toBe("RN");
  });

  it("closes from Cancel and calls nothing", async () => {
    const grant = vi.fn(async () => ({ kind: "granted" as const }));
    const user = userEvent.setup();
    share({ grant });
    await user.click(screen.getByRole("button", { name: "Share" }));
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(grant).not.toHaveBeenCalled();
  });
  it("shortens a long flare id in the shown link, and copies the whole link", async () => {
    const user = userEvent.setup();
    // biome-ignore lint/style/noRestrictedGlobals: BASE-7: the test watches the stubbed clipboard.
    const writeText = vi.spyOn(navigator.clipboard, "writeText");
    render(
      <ShareButton
        flare="3f9c0a17d2b84e6f9a1c"
        title="Release notes for 0.9"
        own
        identity="email"
        viewer="alex@example.org"
        origin="https://flare.example.org"
        api={api()}
        now={() => now}
      />,
    );
    await user.click(screen.getByRole("button", { name: "Share" }));
    expect(screen.getByText("flare.example.org/s/3f9c0a17…")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Copy link" }));
    expect(writeText).toHaveBeenCalledWith("https://flare.example.org/s/3f9c0a17d2b84e6f9a1c");
  });
});
