import type { InboxResult, InboxRow } from "@flare/headless/inbox/list";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { useInbox } from "./useInbox.ts";

function row(id: string, overrides: Partial<InboxRow> = {}): InboxRow {
  return {
    id,
    title: `Flare ${id}`,
    format: "markdown",
    owner: "mei.tanaka@example.com",
    version: 1,
    newComments: 0,
    comments: 0,
    respondsTo: [],
    at: "2026-11-21T17:55:00Z",
    ...overrides,
  };
}

/** An Inbox built from the binding, with no styling. */
function Inbox({
  load,
  onFresh = () => undefined,
}: {
  readonly load: () => Promise<InboxResult>;
  readonly onFresh?: (fresh: number) => void;
}) {
  const inbox = useInbox(load, onFresh);
  const { view } = inbox;
  return (
    <main {...inbox.mainProps}>
      <h1>{inbox.heading}</h1>
      {view.state === "loading" && <span {...view.statusProps} />}
      {view.state === "failed" && (
        <div {...view.alertProps}>
          <p>{view.message}</p>
          {view.retryProps && <button {...view.retryProps} />}
        </div>
      )}
      {view.state === "empty" && <p>{view.message}</p>}
      {view.state === "listed" && (
        <>
          <span>{view.summary}</span>
          <div {...view.filtersProps}>
            {view.filters.map(({ filter, ...props }) => (
              <button key={filter} {...props} />
            ))}
          </div>
          {view.rows.length > 0 ? (
            <ul {...view.listProps}>
              {view.rows.map((each) => (
                <li key={each.id}>{each.title}</li>
              ))}
            </ul>
          ) : (
            <p>{view.emptyFilter}</p>
          )}
          {view.moreProps && <button {...view.moreProps} />}
          {view.limitNote && <p>{view.limitNote}</p>}
          <span {...view.announcementProps} />
        </>
      )}
    </main>
  );
}

const page = (rows: InboxRow[], more = false): InboxResult => ({
  kind: "page",
  page: { rows, more },
});

function answered(...results: InboxResult[]) {
  const queue = [...results];
  return vi.fn(
    async () => queue.shift() ?? { kind: "failed" as const, failure: "no-answer" as const },
  );
}

const many = (count: number) => Array.from({ length: count }, (_, index) => row(String(index)));

describe("the Inbox", () => {
  it("while loading is busy and says Loading the Inbox in a status", () => {
    const load = vi.fn(() => new Promise<InboxResult>(() => undefined));
    render(<Inbox load={load} />);
    expect(screen.getByRole("status")).toHaveTextContent("Loading the Inbox");
    expect(screen.getByRole("main")).toHaveAttribute("aria-busy", "true");
  });

  it("lists the rows with the summary and the three filters, All pressed", async () => {
    const onFresh = vi.fn();
    const rows = [
      row("a", { new: "share" }),
      row("b", { respondsTo: [{ id: "x", title: "Mine" }] }),
      row("c"),
    ];
    render(<Inbox load={answered(page(rows))} onFresh={onFresh} />);
    const list = await screen.findByRole("list", { name: "Flares shared with you" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(3);
    expect(
      screen.getByText("3 flares are shared with you. 1 has something new."),
    ).toBeInTheDocument();
    const filters = screen.getByRole("group", { name: "Show" });
    expect(within(filters).getByRole("button", { name: "All 3" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    expect(within(filters).getByRole("button", { name: "New 1" })).toHaveAttribute(
      "aria-pressed",
      "false",
    );
    expect(within(filters).getByRole("button", { name: "Responses to mine 1" })).toBeVisible();
    expect(screen.getByRole("main")).not.toHaveAttribute("aria-busy");
    expect(onFresh).toHaveBeenLastCalledWith(1);
  });

  it("a filter shows its rows, and one with none says so", async () => {
    const user = userEvent.setup();
    render(<Inbox load={answered(page([row("a"), row("b", { new: "version" })]))} />);
    await user.click(await screen.findByRole("button", { name: "New 1" }));
    expect(screen.getByRole("button", { name: "New 1" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getAllByRole("listitem").map((item) => item.textContent)).toEqual(["Flare b"]);
    await user.click(screen.getByRole("button", { name: "Responses to mine 0" }));
    expect(screen.queryByRole("list")).not.toBeInTheDocument();
    expect(
      screen.getByText("No flare shared with you responds to one of yours."),
    ).toBeInTheDocument();
  });

  it("shows 50 rows, and Show more adds the rest and announces them", async () => {
    const user = userEvent.setup();
    render(<Inbox load={answered(page(many(70)))} />);
    expect(await screen.findAllByRole("listitem")).toHaveLength(50);
    await user.click(screen.getByRole("button", { name: "Show more" }));
    expect(screen.getAllByRole("listitem")).toHaveLength(70);
    expect(screen.queryByRole("button", { name: "Show more" })).not.toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Added 20 flares");
  });

  it("an Inbox past its 500 says only the most recent show", async () => {
    render(<Inbox load={answered(page([row("a")], true))} />);
    expect(await screen.findByText(/Only the 500 flares/)).toBeInTheDocument();
  });

  it("an empty Inbox says so and counts nothing new", async () => {
    const onFresh = vi.fn();
    render(<Inbox load={answered(page([]))} onFresh={onFresh} />);
    expect(await screen.findByText(/No flare is shared with you yet/)).toBeInTheDocument();
    expect(onFresh).toHaveBeenLastCalledWith(0);
  });

  it("a load with no answer offers Retry, and Retry loads again", async () => {
    const user = userEvent.setup();
    const load = answered({ kind: "failed", failure: "no-answer" }, page([row("a")]));
    render(<Inbox load={load} />);
    expect(await screen.findByRole("alert")).toHaveTextContent("Flare did not answer");
    await user.click(screen.getByRole("button", { name: "Retry" }));
    expect(await screen.findAllByRole("listitem")).toHaveLength(1);
    expect(load).toHaveBeenCalledTimes(2);
  });

  it("an ended session says to reload and offers no Retry", async () => {
    render(<Inbox load={answered({ kind: "failed", failure: "signed-out" })} />);
    expect(await screen.findByRole("alert")).toHaveTextContent("your session ended");
    expect(screen.queryByRole("button", { name: "Retry" })).not.toBeInTheDocument();
  });
});
