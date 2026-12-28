// The network owner of the comments section (BASE-7). Every request goes
// through `request`, which sends the session cookie to this origin, parses
// the answer with the caller's schema and throws an ApiError for every
// failure, because TanStack Query takes a thrown error as a query's or a
// mutation's failure (BASE-23).
// zod compiles a faster parser with `new Function` unless it runs jitless.
// The reading page's policy has no 'unsafe-eval', so the attempt would be
// reported as a policy violation; jitless parsing never makes it.
// @crumbkit/web/zod sets it before any schema is built, so every module
// that builds a schema imports `z` from there.
import type { z } from "@crumbkit/web/zod";
import { problemDocumentSchema } from "./generated/problemDocumentSchema.ts";

/**
 * Why a request failed. A refusal (403 or 404), a full flare (409), a
 * writer who wrote the most one person may on the flare (409 with the code
 * `flare::comments::too_many_yours`), an ended session (401) and invalid
 * text (400) are answers the server will repeat, so nothing retries them.
 */
export type ApiFailure =
  | "no-answer"
  | "refused"
  | "full"
  | "yours-full"
  | "signed-out"
  | "invalid"
  | "failed"
  | "malformed";

export class ApiError extends Error {
  readonly kind: ApiFailure;
  readonly status: number | undefined;

  constructor(kind: ApiFailure, status?: number, options?: ErrorOptions) {
    super(status === undefined ? kind : `${kind} (${status})`, options);
    this.name = "ApiError";
    this.kind = kind;
    this.status = status;
  }
}

function failureOf(status: number): ApiFailure {
  switch (status) {
    case 400:
      return "invalid";
    case 401:
      return "signed-out";
    case 403:
    case 404:
      return "refused";
    case 409:
      return "full";
    default:
      return "failed";
  }
}

/** The problem document's code, which only a 409 needs to tell its two limits apart. */
const problemCode = problemDocumentSchema.pick({ code: true });

/** The kind of a 409: the writer's own limit when its code says so, and a full flare otherwise. */
async function conflictOf(response: Response): Promise<ApiFailure> {
  try {
    const parsed = problemCode.safeParse(await response.json());
    return parsed.success && parsed.data.code === "flare::comments::too_many_yours"
      ? "yours-full"
      : "full";
  } catch {
    return "full";
  }
}

/** The failure of an answer that is not ok. */
async function refusalOf(response: Response): Promise<ApiError> {
  const kind = response.status === 409 ? await conflictOf(response) : failureOf(response.status);
  return new ApiError(kind, response.status);
}

/** Sends `init` to `path` on this origin and parses the answer with `schema`. */
export async function request<T>(
  path: string,
  schema: z.ZodType<T>,
  init: RequestInit = {},
): Promise<T> {
  let response: Response;
  try {
    response = await fetch(path, { ...init, credentials: "same-origin" });
  } catch (cause) {
    throw new ApiError("no-answer", undefined, { cause });
  }
  if (!response.ok) throw await refusalOf(response);
  let body: unknown;
  try {
    body = await response.json();
  } catch (cause) {
    throw new ApiError("malformed", response.status, { cause });
  }
  const parsed = schema.safeParse(body);
  if (!parsed.success) {
    throw new ApiError("malformed", response.status, { cause: parsed.error });
  }
  return parsed.data;
}

/**
 * Reads the text at `path` on this origin, such as a reading page's HTML,
 * and throws an ApiError for every failure, as `request` does.
 */
export async function requestText(path: string): Promise<string> {
  let response: Response;
  try {
    response = await fetch(path, { credentials: "same-origin" });
  } catch (cause) {
    throw new ApiError("no-answer", undefined, { cause });
  }
  if (!response.ok) throw new ApiError(failureOf(response.status), response.status);
  try {
    return await response.text();
  } catch (cause) {
    throw new ApiError("malformed", response.status, { cause });
  }
}

/**
 * Sends `init` to `path` on this origin with the session cookie, and
 * answers the response, or none when nothing answered. The sharing dialog
 * reads a refusal's problem document from it.
 */
export async function send(path: string, init: RequestInit): Promise<Response | undefined> {
  try {
    return await fetch(path, { ...init, credentials: "same-origin" });
  } catch {
    return undefined;
  }
}
