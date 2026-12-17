// The Inbox page as artboard 05 of Flare mockup v2 (Dra1jx7KZfqQRZJ4AfUowd,
// version 1795398722-d0da) draws it, with flare-server's Inbox route stood
// in for by a stubbed fetch.
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { InboxPage } from "./Page.tsx";

const NOW = Date.parse("2026-11-23T10:00:00Z");

function json(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

const base = { comments: 0, responds_to: [], version: 1, format: "markdown" };
const weather = {
  ...base,
  id: "f1",
  title: "Weather holds for the island ferry",
  owner: "ana.okafor@example.com",
  version: 3,
  team: "harbour-ops",
  new: { kind: "comments", count: 1 },
  comments: 3,
  at: "2026-11-22T11:27:00Z",
};
const review = {
  ...base,
  id: "f2",
  title: "Review: winter timetable, Sunday gaps",
  owner: "jonas.weber@example.com",
  new: { kind: "response" },
  responds_to: [{ id: "f9", title: "Winter timetable draft" }],
  at: "2026-11-22T08:40:00Z",
};
const flight = {
  ...base,
  id: "f3",
  title: "Flight plan: replace the Sandpiper's ramp sensor",
  owner: "mei.tanaka@example.com",
  new: { kind: "share" },
  at: "2026-11-21T17:55:00Z",
};
const gusts = {
  ...base,
  id: "f4",
  title: "Gusts at mid-channel, October 2026",
  format: "html",
  owner: "tomas.rivera@example.com",
  team: "harbour-ops",
  at: "2026-11-19T10:12:00Z",
};
const roster = {
  ...base,
  id: "f5",
  title: "Crew roster rules for held sailings",
  owner: "ana.okafor@example.com",
  comments: 4,
  at: "2026-11-17T15:20:00Z",
};

/** The items of a row's meta line, as the flex gap spaces them. */
function meta(row: HTMLElement): string[] {
  return [...(row.querySelector(".item-meta")?.children ?? [])].map(
    (item) => item.textContent ?? "",
  );
}

function show(...answers: Response[]) {
  const fetch = vi.fn(async () => answers.shift() ?? json(503, {}));
  vi.stubGlobal("fetch", fetch);
  const onFresh = vi.fn();
  render(<InboxPage onFresh={onFresh} now={() => NOW} timeZone="UTC" />);
  return { fetch, onFresh };
}

describe("the Inbox page", () => {
  it("names the flares and the new ones, with the three filters", async () => {
    const { onFresh } = show(
      json(200, { items: [weather, review, flight, gusts, roster], more: false }),
    );
    expect(await screen.findByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
    expect(
      await screen.findByText("5 flares are shared with you. 3 have something new."),
    ).toBeVisible();
    const filters = screen.getByRole("group", { name: "Show" });
    expect(
      within(filters)
        .getAllByRole("button")
        .map((button) => button.textContent),
    ).toEqual(["All 5", "New 3", "Responses to mine 1"]);
    expect(within(filters).getByRole("button", { name: "All 5" })).toHaveClass("chip", "blue");
    expect(within(filters).getByRole("button", { name: "New 3" })).not.toHaveClass("blue");
    expect(onFresh).toHaveBeenLastCalledWith(3);
  });

  it("draws a new row with a dot, its meta line and one chip, as artboard 05 does", async () => {
    show(json(200, { items: [weather, review, flight], more: false }));
    const list = await screen.findByRole("list", { name: "Flares shared with you" });
    const [first, second, third] = within(list).getAllByRole("listitem");
    if (!first || !second || !third) throw new Error("three rows");
    expect(first).toHaveClass("item", "unread");
    expect(within(first).getByRole("img", { name: "New" })).toHaveClass("dot");
    expect(within(first).getByRole("link", { name: weather.title })).toHaveAttribute(
      "href",
      "/s/f1",
    );
    expect(meta(first)).toEqual([
      "Markdown",
      "ana.okafor@example.com",
      "· shared with team:harbour-ops",
      "· version 3",
    ]);
    expect(within(first).getByText("team:harbour-ops")).toHaveClass("mono");
    expect(within(first).getByText("22 Nov, 11:27")).toBeVisible();
    expect(within(first).getByText("1 new comment")).toHaveClass("chip", "blue");
    expect(within(second).getByText("new response")).toHaveClass("chip", "green");
    expect(meta(second).slice(2)).toEqual([
      "· shared with you",
      "· version 1",
      "· responds to your Winter timetable draft",
    ]);
    expect(within(second).getByRole("link", { name: "Winter timetable draft" })).toHaveAttribute(
      "href",
      "/s/f9",
    );
    expect(within(third).getByText("new share")).toHaveClass("chip", "blue");
  });

  it("draws a row with nothing new with no dot and its comment count", async () => {
    show(json(200, { items: [gusts, roster], more: false }));
    const list = await screen.findByRole("list", { name: "Flares shared with you" });
    const [first, second] = within(list).getAllByRole("listitem");
    if (!first || !second) throw new Error("two rows");
    expect(first).not.toHaveClass("unread");
    expect(within(first).queryByRole("img", { name: "New" })).not.toBeInTheDocument();
    expect(first.querySelector(".dot.read")).toBeInTheDocument();
    expect(within(first).getByText("HTML · sandboxed")).toHaveClass("chip");
    expect(within(first).getByText("No comments")).not.toHaveClass("chip");
    expect(within(second).getByText("4 comments")).toBeVisible();
  });

  it("New and Responses to mine filter the rows in the page", async () => {
    const user = userEvent.setup();
    const { fetch } = show(json(200, { items: [weather, review, gusts], more: false }));
    await user.click(await screen.findByRole("button", { name: "Responses to mine 1" }));
    expect(screen.getAllByRole("listitem")).toHaveLength(1);
    expect(screen.getByRole("button", { name: "Responses to mine 1" })).toHaveClass("blue");
    await user.click(screen.getByRole("button", { name: "New 2" }));
    expect(screen.getAllByRole("listitem")).toHaveLength(2);
    expect(fetch).toHaveBeenCalledTimes(1);
  });

  it("an Inbox past its 500 says only the most recent show", async () => {
    show(json(200, { items: [roster], more: true }));
    expect(await screen.findByText(/Only the 500 flares most recently shared/)).toBeVisible();
  });

  it("an empty Inbox says nothing is shared yet", async () => {
    show(json(200, { items: [], more: false }));
    expect(await screen.findByText(/No flare is shared with you yet/)).toBeVisible();
  });

  it("a read with no answer offers Retry, which reads again", async () => {
    const user = userEvent.setup();
    const { fetch } = show(json(503, {}), json(200, { items: [roster], more: false }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The Inbox did not load because Flare did not answer.",
    );
    await user.click(screen.getByRole("button", { name: "Retry" }));
    expect(await screen.findAllByRole("listitem")).toHaveLength(1);
    expect(fetch).toHaveBeenCalledTimes(2);
  });
});
