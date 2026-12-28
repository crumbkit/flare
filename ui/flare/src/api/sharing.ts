// The sharing dialog's resources: the functions the headless dialog calls,
// each answering a result for every outcome so the dialog never sees a
// thrown error. They read the contract's GrantList, RecipientList, TeamList
// and ProblemDocument through the schemas that kubb generates from
// schema/flare-api.schema.json. A refused grant keeps the problem document's
// code and the recipient it refused, when it names one.
import type { z } from "@crumbkit/web/zod";
import type { GrantOutcome, GrantRequest } from "@flare/headless/sharing/dialog";
import type {
  GrantEntry,
  GrantListResult,
  RevokeBody,
  RevokeResult,
} from "@flare/headless/sharing/grants";
import type { SuggestionSource, TeamOption } from "@flare/headless/sharing/suggestions";
import { request, send } from "./client.ts";
import type { grantEntrySchema } from "./generated/grantEntrySchema.ts";
import { grantListSchema } from "./generated/grantListSchema.ts";
import { problemDocumentSchema } from "./generated/problemDocumentSchema.ts";
import { recipientListSchema } from "./generated/recipientListSchema.ts";
import { teamListSchema } from "./generated/teamListSchema.ts";

/** How many past recipients one suggestion read asks for. */
const SUGGESTED = 8;

/** The fields of a refusal's problem document that the dialog reads. */
const wireProblem = problemDocumentSchema.pick({ code: true, recipient: true });

const JSON_HEADERS = { "Content-Type": "application/json" };

const grantsPath = (id: string) => `/api/grants/${encodeURIComponent(id)}`;

function entry(wire: z.infer<typeof grantEntrySchema>): GrantEntry {
  return {
    grantee: wire.grantee,
    kind: wire.kind,
    role: wire.role,
    state: wire.state,
    grantedBy: wire.granted_by,
    created: wire.created,
    ...(wire.audience == null ? {} : { audience: wire.audience }),
  };
}

/** Reads the grants of the flare `id`. */
export function grantsLoader(id: string): () => Promise<GrantListResult> {
  return async () => {
    try {
      const wire = await request(grantsPath(id), grantListSchema);
      const everyone = wire.everyone;
      return {
        kind: "listed",
        list: {
          items: wire.items.map(entry),
          ...(everyone == null
            ? {}
            : {
                everyone:
                  everyone.kind === "available"
                    ? { available: true, audience: everyone.audience, refusal: undefined }
                    : { available: false, audience: undefined, refusal: everyone.code },
              }),
        },
      };
    } catch {
      return { kind: "failed" };
    }
  };
}

/** Grants the flare `id` to the picks of one Share. */
export function granter(id: string): (body: GrantRequest) => Promise<GrantOutcome> {
  return async (body) => {
    const response = await send(grantsPath(id), {
      method: "POST",
      headers: JSON_HEADERS,
      body: JSON.stringify(body),
    });
    if (response === undefined) return { kind: "no-answer" };
    if (response.ok) return { kind: "granted" };
    let parsed: z.infer<typeof wireProblem>;
    try {
      parsed = wireProblem.parse(await response.json());
    } catch {
      return { kind: "no-answer" };
    }
    return {
      kind: "refused",
      code: parsed.code,
      ...(parsed.recipient == null ? {} : { recipient: parsed.recipient }),
    };
  };
}

/** Ends one grant of the flare `id`. */
export function revoker(id: string): (body: RevokeBody) => Promise<RevokeResult> {
  return async (body) => {
    const response = await send(grantsPath(id), {
      method: "DELETE",
      headers: JSON_HEADERS,
      body: JSON.stringify(body),
    });
    return response?.ok ? { kind: "revoked" } : { kind: "failed" };
  };
}

async function teams(): Promise<readonly TeamOption[] | undefined> {
  try {
    const wire = await request("/api/teams", teamListSchema);
    return wire.items.map(({ name, members, role }) => ({ name, members, role }));
  } catch {
    return undefined;
  }
}

/**
 * Reads the caller's past recipients that match a query, and the caller's
 * teams, which it reads once. It answers undefined only when neither read
 * has an answer.
 */
export function suggester(): (query: string) => Promise<SuggestionSource | undefined> {
  let known: Promise<readonly TeamOption[] | undefined> | undefined;
  return async (query) => {
    known ??= teams();
    const pairs = new URLSearchParams({ q: query, limit: String(SUGGESTED) });
    const [recipients, mine] = await Promise.all([
      request(`/api/recipients?${pairs}`, recipientListSchema).catch(() => undefined),
      known,
    ]);
    if (mine === undefined) known = undefined;
    if (recipients === undefined && mine === undefined) return undefined;
    return {
      recipients: (recipients?.items ?? []).map((wire) => ({
        person: wire.person,
        lastShared: wire.last_shared,
        shares: wire.shares,
      })),
      teams: mine ?? [],
    };
  };
}

/** Forgets one past recipient, and answers whether Flare did. */
export function forgetter(): (person: string) => Promise<boolean> {
  return async (person) => {
    const response = await send(`/api/recipients/${encodeURIComponent(person)}`, {
      method: "DELETE",
      headers: JSON_HEADERS,
    });
    return response?.ok ?? false;
  };
}
