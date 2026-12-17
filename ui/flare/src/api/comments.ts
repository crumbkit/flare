// The comments resource: the schemas of the contract's comment types
// (schema/flare-api.schema.json), the query of one flare's thread and the
// write of a comment or a reply. Both turn the contract's form into the
// headless core's thread, with each author named by their identifier.
import type { Anchor } from "@flare/headless/comments/anchor";
import {
  type Comment,
  isCommentId,
  isReplyId,
  type Posted,
  type Reply,
  type Thread,
} from "@flare/headless/comments/thread";
import { queryOptions } from "@tanstack/react-query";
import { z } from "zod";
import { ApiError, request } from "./client.ts";

const commentId = z.string().refine(isCommentId);
const replyId = z.string().refine(isReplyId);

export const wireReply = z.object({
  id: replyId,
  flare: z.string(),
  parent: commentId,
  author: z.string(),
  at: z.string(),
  edited: z.string().nullish(),
  /** The text; absent once its author deleted it, and that absence alone says so. */
  body: z.string().nullish(),
});

export const wireAnchor = z.strictObject({
  quote: z.string(),
  prefix: z.string(),
  suffix: z.string(),
  version: z.number().int().positive(),
});

export const wireComment = z.object({
  id: commentId,
  flare: z.string(),
  author: z.string(),
  at: z.string(),
  edited: z.string().nullish(),
  /** The text; absent once its author deleted it, and that absence alone says so. */
  body: z.string().nullish(),
  anchor: wireAnchor.nullish(),
  replies: z.array(wireReply),
});

export const wireThread = z.object({
  flare: z.string(),
  comments: z.array(wireComment),
});

export const wirePosted = z.discriminatedUnion("kind", [
  wireComment.extend({ kind: z.literal("comment") }),
  wireReply.extend({ kind: z.literal("reply") }),
]);

type WireReply = z.infer<typeof wireReply>;
type WireComment = z.infer<typeof wireComment>;

// The section shows no edited mark and no deleted reply: editing and
// deleting from the browser come in a later slice, and until then a
// deleted reply is left out and an edited post shows its current text. A
// deleted comment stays only while replies hang from it. A post without a
// body is deleted.
function reply(wire: WireReply & { readonly body: string }): Reply {
  return {
    kind: "reply",
    id: wire.id,
    parent: wire.parent,
    author: { name: wire.author },
    body: wire.body,
    at: wire.at,
  };
}

/** Whether `wire` still has its text, which a deleted comment or reply has not. */
function live<T extends { readonly body?: string | null | undefined }>(
  wire: T,
): wire is T & { readonly body: string } {
  return typeof wire.body === "string";
}

function comment(wire: WireComment): Comment | undefined {
  const replies = wire.replies.filter(live).map(reply);
  if (!live(wire)) {
    return replies.length === 0
      ? undefined
      : { kind: "comment", id: wire.id, deleted: true, replies };
  }
  return {
    kind: "comment",
    id: wire.id,
    deleted: false,
    author: { name: wire.author },
    body: wire.body,
    at: wire.at,
    ...(wire.anchor ? { anchor: wire.anchor } : {}),
    replies,
  };
}

function thread(wire: z.infer<typeof wireThread>): Thread {
  return wire.comments.flatMap((each) => comment(each) ?? []);
}

/** The thread of flare `flare`, oldest comment first. */
export function commentsQuery(flare: string) {
  return queryOptions({
    queryKey: ["comments", "thread", flare],
    queryFn: async () =>
      thread(await request(`/api/comments?flare=${encodeURIComponent(flare)}`, wireThread)),
  });
}

/** What `POST /api/comments` takes: a comment, a comment on page text, or a reply to `parent`. */
export interface NewComment {
  readonly flare: string;
  readonly parent?: string;
  readonly body: string;
  readonly key: string;
  readonly anchor?: Anchor;
}

/** Writes a comment or a reply and returns it as the server stored it. */
export async function postComment(draft: NewComment): Promise<Posted> {
  const posted = await request("/api/comments", wirePosted, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(draft),
  });
  switch (posted.kind) {
    case "comment": {
      const stored = comment({ ...posted, replies: [] });
      if (stored === undefined) throw new ApiError("malformed");
      return stored;
    }
    case "reply":
      if (!live(posted)) throw new ApiError("malformed");
      return reply(posted);
  }
}
