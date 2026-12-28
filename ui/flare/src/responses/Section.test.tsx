// The responses section as artboard 04 of Flare mockup v2
// (Dra1jx7KZfqQRZJ4AfUowd, version 1795398722-d0da) draws it, with
// flare-server's responses route stood in for by a stubbed fetch.
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ResponsesSection } from "./Section.tsx";

const NOW = "2026-11-23T10:00:00Z";

function json(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

const review = {
  id: "r1",
  title: "Review: weather holds, with the deck plans",
  format: "markdown",
  owner: "jonas.weber@example.com",
  version: 3,
  at: "2026-11-22T08:01:00Z",
  also: [],
  comments: 2,
};
const counter = {
  id: "r2",
  title: "Counter-proposal: hold by wave height as well as gust",
  format: "markdown",
  owner: "mei.tanaka@example.com",
  version: 2,
  at: "2026-11-20T14:48:00Z",
  also: [{ id: "f2", title: "Winter timetable draft" }],
  comments: 5,
};
const gusts = {
  id: "r3",
  title: "Gusts at mid-channel, October 2026",
  format: "html",
  owner: "tomas.rivera@example.com",
  version: 1,
  at: "2026-11-19T10:12:00Z",
  also: [],
  comments: 0,
};

function show(...answers: Response[]) {
  const fetch = vi.fn(async () => answers.shift() ?? json(503, {}));
  vi.stubGlobal("fetch", fetch);
  const onHidden = vi.fn();
  render(
    <ResponsesSection
      flare="3f9c0a17e2b44d6f8a1c5b7e9d20f4a6"
      onHidden={onHidden}
      now={() => Date.parse(NOW)}
      timeZone="UTC"
    />,
  );
  return { fetch, onHidden };
}

const page = (responses: unknown[], before?: string) =>
  json(200, {
    flare: "3f9c0a17e2b44d6f8a1c5b7e9d20f4a6",
    items: responses,
    ...(before ? { before } : {}),
  });

describe("artboard 04: the responses between the page and its comments", () => {
  it("lists each response with its format, owner, version, others, date and comments", async () => {
    show(page([review, counter, gusts]));
    const list = await screen.findByRole("list", { name: "Responses" });
    expect(screen.getByText("3 shares respond to this page")).toBeInTheDocument();
    const rows = within(list).getAllByRole("listitem");
    expect(rows).toHaveLength(3);
    const [first, second, third] = rows;
    if (!first || !second || !third) throw new Error("three rows");
    expect(within(first).getByRole("link", { name: review.title })).toHaveAttribute(
      "href",
      "/s/r1",
    );
    expect(first).toHaveTextContent("Markdown");
    expect(first).toHaveTextContent("jonas.weber@example.com");
    expect(first).toHaveTextContent("· responds to version 3");
    expect(first).toHaveTextContent("22 Nov, 08:01");
    expect(first).toHaveTextContent("2 comments");
    expect(within(second).getByRole("link", { name: "Winter timetable draft" })).toHaveAttribute(
      "href",
      "/s/f2",
    );
    expect(second).toHaveTextContent("· also responds to Winter timetable draft");
    expect(third).toHaveTextContent("HTML · sandboxed");
    expect(third).toHaveTextContent("No comments");
  });

  it("shows the command that responds to this page, and Copy copies it", async () => {
    const writeText = vi.fn(async () => undefined);
    vi.stubGlobal("navigator", { clipboard: { writeText } });
    show(page([review]));
    await screen.findByRole("list", { name: "Responses" });
    expect(screen.getByText("Respond from the command line")).toBeInTheDocument();
    const command = "flare share <file> --re 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6";
    expect(screen.getByText(command)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Copy" }));
    expect(writeText).toHaveBeenCalledWith(command);
    expect(await screen.findByRole("button", { name: "Copied" })).toBeInTheDocument();
  });

  it("says Copy failed when the browser offers no clipboard", async () => {
    vi.stubGlobal("navigator", {});
    show(page([review]));
    await screen.findByRole("list", { name: "Responses" });
    await userEvent.click(screen.getByRole("button", { name: "Copy" }));
    expect(await screen.findByRole("button", { name: "Copy failed" })).toBeInTheDocument();
  });

  it("Show more reads the page below the cursor and announces how many it added", async () => {
    const { fetch } = show(page([review], "fr1.one"), page([counter, gusts]));
    expect(await screen.findByText("1+ shares respond to this page")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Show more" }));
    expect(await screen.findByText("3 shares respond to this page")).toBeInTheDocument();
    expect(fetch).toHaveBeenLastCalledWith(
      "/api/shares/3f9c0a17e2b44d6f8a1c5b7e9d20f4a6/responses?before=fr1.one",
      expect.anything(),
    );
    expect(screen.getByText("Added 2 responses")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Show more" })).not.toBeInTheDocument();
  });

  it("hides the section when no response is visible, and when the reader lost access", async () => {
    const none = show(page([]));
    await vi.waitFor(() => expect(none.onHidden).toHaveBeenCalledTimes(1));
    expect(screen.queryByRole("list")).not.toBeInTheDocument();
  });

  it("hides the section when the reader can no longer open the page", async () => {
    const gone = show(json(404, { code: "flare::shares::not_found" }));
    await vi.waitFor(() => expect(gone.onHidden).toHaveBeenCalledTimes(1));
  });

  it("offers Retry when Flare did not answer, and Retry loads the list", async () => {
    show(json(503, {}), page([review]));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(
      "The responses did not load because Flare did not answer. The page above is unaffected.",
    );
    await userEvent.click(within(alert).getByRole("button", { name: "Retry" }));
    expect(await screen.findByRole("list", { name: "Responses" })).toBeInTheDocument();
  });
});
