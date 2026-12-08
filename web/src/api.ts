// The server's /api/v1 JSON. The shapes here are written by hand until
// `src/api/schema.d.ts` is generated from `openapi.json`: then `call` takes an
// operation ID and the types below come from the schema.

/** The error body every operation answers with: `{ error: { code, message, fields? } }`. */
type ErrorBody = { error?: { code?: string; message?: string; fields?: Record<string, string[]> } };

export class ApiFailure extends Error {
  constructor(
    readonly status: number,
    message: string,
    readonly code?: string,
  ) {
    super(message);
  }
}

/** What `GET /api/v1/me` answers. */
export type Me = {
  id: string;
  email: string;
  name?: string;
  picture_url?: string;
};

const BASE = "/api/v1";

export async function call<T>(method: string, path: string, body?: unknown): Promise<T> {
  const response = await fetch(`${BASE}${path}`, {
    method,
    credentials: "same-origin",
    headers: body === undefined ? {} : { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!response.ok) throw await failure(response);
  if (response.status === 202 || response.status === 204) return undefined as T;
  return (await response.json()) as T;
}

async function failure(response: Response): Promise<ApiFailure> {
  if (response.status === 429) {
    const wait = response.headers.get("Retry-After");
    const when = wait ? `in ${waitWords(Number(wait))}` : "later";
    return new ApiFailure(429, `Too many tries. Try again ${when}.`, "rate_limited");
  }
  try {
    const { error } = (await response.json()) as ErrorBody;
    if (error?.message) return new ApiFailure(response.status, sentence(error.message), error.code);
  } catch {
    // Not JSON: a proxy's page. The status says enough.
  }
  return new ApiFailure(response.status, `The server answered ${response.status}.`);
}

function waitWords(secs: number): string {
  if (!Number.isFinite(secs) || secs <= 90) return `${Math.max(1, Math.round(secs || 1))} seconds`;
  return `${Math.ceil(secs / 60)} minutes`;
}

/** The server writes lowercase fragments; the page shows sentences. */
export function sentence(text: string): string {
  const first = text.charAt(0).toUpperCase() + text.slice(1);
  return /[.!?]$/.test(first) ? first : `${first}.`;
}

export const api = {
  me: () => call<Me>("GET", "/me"),
  signOut: () => call<void>("POST", "/auth/sign-out"),
};
