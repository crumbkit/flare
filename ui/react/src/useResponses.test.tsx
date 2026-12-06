import type { LoadResult, ResponseRow } from "@flare/headless/responses/list";
import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { useResponses } from "./useResponses.ts";

function row(id: string): ResponseRow {
  return {
    id,
    title: `Response ${id}`,
    format: "markdown",
    owner: "mei.tanaka@example.com",
    version: 2,
    at: "2026-11-20T14:48:00Z",
    also: [],
    comments: 0,
  };
}

/** A responses section built from the binding, with no styling. */
function Section({ load }: { readonly load: (before?: string) => Promise<LoadResult> }) {
  const responses = useResponses(load, "responses-heading");
  const { view } = responses;
  if (view.state === "hidden") return null;
  return (
    <section aria-labelledby="responses-heading" {...responses.sectionProps}>
      <h2 id="responses-heading">{responses.heading}</h2>
      {view.state === "loading" && <span {...view.statusProps} />}
      {view.state === "failed" && (
        <div {...view.alertProps}>
          <p>{view.message}</p>
          {view.retryProps && <button {...view.retryProps} />}
        </div>
      )}
      {view.state === "listed" && (
        <>
          <span>{view.summary}</span>
          <ul {...view.listProps}>
            {view.rows.map((each) => (
              <li key={each.id}>{each.title}</li>
            ))}
          </ul>
          {view.moreProps && <button {...view.moreProps} />}
          {view.moreFailed && <p role="alert">{view.moreFailed}</p>}
          <span {...view.announcementProps} />
        </>
      )}
    </section>
  );
}

function answered(...results: LoadResult[]) {
  const queue = [...results];
  return vi.fn(
    async () => queue.shift() ?? { kind: "failed" as const, failure: "no-answer" as const },
  );
}

const page = (rows: ResponseRow[], before?: string): LoadResult => ({
  kind: "page",
  page: before === undefined ? { rows } : { rows, before },
});

describe("the responses section", () => {
  it("while loading is busy and says Loading responses in a status", () => {
    const load = vi.fn(() => new Promise<LoadResult>(() => undefined));
    render(<Section load={load} />);
    expect(screen.getByRole("status")).toHaveTextContent("Loading responses");
    expect(screen.getByRole("region")).toHaveAttribute("aria-busy", "true");
    expect(load).toHaveBeenCalledTimes(1);
  });

  it("lists the rows in a list named by the heading, with the count beside it", async () => {
    render(<Section load={answered(page([row("a"), row("b")]))} />);
    const list = await screen.findByRole("list", { name: "Responses" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(2);
    expect(screen.getByText("2 shares respond to this page")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Show more" })).not.toBeInTheDocument();
    expect(screen.getByRole("region")).not.toHaveAttribute("aria-busy");
  });

  it("shows nothing when no response is visible or the reader lost access", async () => {
    const none = render(<Section load={answered(page([]))} />);
    await act(async () => undefined);
    expect(none.container).toBeEmptyDOMElement();
    none.unmount();
    const gone = render(<Section load={answered({ kind: "failed", failure: "gone" })} />);
    await act(async () => undefined);
    expect(gone.container).toBeEmptyDOMElement();
  });

  it("Show more adds the next page and announces how many rows it added", async () => {
    const load = answered(page([row("a")], "fr1.one"), page([row("b"), row("c")]));
    render(<Section load={load} />);
    expect(await screen.findByText("1+ shares respond to this page")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Show more" }));
    expect(await screen.findByText("3 shares respond to this page")).toBeInTheDocument();
    expect(screen.getAllByRole("listitem")).toHaveLength(3);
    expect(screen.getByRole("status")).toHaveTextContent("Added 2 responses");
    expect(load).toHaveBeenLastCalledWith("fr1.one");
  });

  it("a failed first page shows an alert whose Retry loads again", async () => {
    const load = answered({ kind: "failed", failure: "no-answer" }, page([row("a")]));
    render(<Section load={load} />);
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The responses did not load because Flare did not answer. The page above is unaffected.",
    );
    await userEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(await screen.findByRole("list", { name: "Responses" })).toBeInTheDocument();
  });

  it("an ended session says so and offers no Retry", async () => {
    render(<Section load={answered({ kind: "failed", failure: "signed-out" })} />);
    expect(await screen.findByRole("alert")).toHaveTextContent("your session ended");
    expect(screen.queryByRole("button", { name: "Retry" })).not.toBeInTheDocument();
  });

  it("a failed later page keeps the rows, says so, and Show more asks again", async () => {
    const load = answered(
      page([row("a")], "fr1.one"),
      { kind: "failed", failure: "no-answer" },
      page([row("b")]),
    );
    render(<Section load={load} />);
    await userEvent.click(await screen.findByRole("button", { name: "Show more" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("More responses did not load");
    expect(screen.getAllByRole("listitem")).toHaveLength(1);
    await userEvent.click(screen.getByRole("button", { name: "Show more" }));
    expect(await screen.findByText("2 shares respond to this page")).toBeInTheDocument();
  });
});
