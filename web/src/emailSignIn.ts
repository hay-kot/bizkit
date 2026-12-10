import { sentence } from "./api";

// The email sign-in routes are raw routes of the server, not part of /api/v1: their errors are
// `{"error":"expired"}`, except a bad email, which has the API's field error shape.

/** Why a start or verify did not work. */
export type Problem = "invalid" | "expired" | "limited" | "unavailable" | "failed";

export type StartResult = { ok: true } | { ok: false; problem: Problem; message: string };
export type VerifyResult = { ok: true; next: string } | { ok: false; problem: Problem };

/** What a person gives to redeem a key: the token of the mailed link, or the address and the typed code. */
export type VerifyInput = { token: string } | { email: string; code: string };

const INVALID_EMAIL = "Enter an email address like name@example.com.";

type FieldBody = { error?: { fields?: Record<string, string[]> } };

/** The complaint about the email field in a 422 body, or a plain one when the body has none. */
export function emailFieldMessage(body: unknown): string {
  const first = (body as FieldBody | undefined)?.error?.fields?.["email"]?.[0];
  return first ? sentence(`email ${first}`) : INVALID_EMAIL;
}

/** Maps the status of an answer to a problem. */
export function problemFor(status: number): Problem {
  if (status === 422) return "invalid";
  if (status === 401) return "expired";
  if (status === 429) return "limited";
  if (status === 404) return "unavailable";
  return "failed";
}

/**
 * Uppercases a typed code, drops what is not a letter or digit, and shows it as XXXX-XXXX. The server accepts
 * any spacing and dashes; this only helps the eye while someone types or pastes.
 */
export function formatCode(raw: string): string {
  const chars = raw
    .replace(/[^a-z0-9]/gi, "")
    .toUpperCase()
    .slice(0, 8);
  return chars.length > 4 ? `${chars.slice(0, 4)}-${chars.slice(4)}` : chars;
}

/** True when the code has all 8 characters. */
export function codeComplete(code: string): boolean {
  return code.replace(/[^a-z0-9]/gi, "").length === 8;
}

/** The words under the code field, or in the link page, for a failed verify. */
export function verifyMessage(problem: Problem, via: "code" | "link"): string {
  switch (problem) {
    case "expired":
      return via === "code"
        ? "That code is wrong or expired. Ask for a new key."
        : "This link is used, expired, or was opened in another browser. Open it in the browser where you asked for it, or type the code from the mail on the sign-in page.";
    case "limited":
      return "Too many tries. Wait a minute and try again.";
    case "unavailable":
      return "Email sign-in isn't available right now.";
    default:
      return "Couldn't sign you in. Try again in a minute.";
  }
}

/** The words next to the email field for a failed start. */
export function startMessage(problem: Problem, body?: unknown): string {
  switch (problem) {
    case "invalid":
      return emailFieldMessage(body);
    case "limited":
      return "Too many tries. Wait a minute and try again.";
    case "unavailable":
      return "Email sign-in isn't available right now.";
    default:
      return "Couldn't send the key. Try again in a minute.";
  }
}

async function post(path: string, body: unknown): Promise<{ status: number; json: unknown }> {
  const response = await fetch(path, {
    method: "POST",
    credentials: "same-origin",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  const json: unknown = await response.json().catch(() => undefined);
  return { status: response.status, json };
}

/** Asks the server to mail a sign-in key. The answer is the same for every plausible address. */
export async function startEmailSignIn(email: string, next: string): Promise<StartResult> {
  try {
    const { status, json } = await post(
      "/auth/email/start",
      next === "/" ? { email } : { email, next },
    );
    if (status === 202) return { ok: true };
    const problem = problemFor(status);
    return { ok: false, problem, message: startMessage(problem, json) };
  } catch {
    return { ok: false, problem: "failed", message: startMessage("failed") };
  }
}

/** Redeems a key. On success the session cookie is set and `next` is where to go. */
export async function verifyEmailSignIn(input: VerifyInput): Promise<VerifyResult> {
  try {
    const { status, json } = await post("/auth/email/verify", input);
    if (status === 200) {
      const next = (json as { next?: unknown } | undefined)?.next;
      return { ok: true, next: typeof next === "string" ? next : "/" };
    }
    return { ok: false, problem: problemFor(status) };
  } catch {
    return { ok: false, problem: "failed" };
  }
}
