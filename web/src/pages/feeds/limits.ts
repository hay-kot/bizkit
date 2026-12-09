import type { Feed } from "./api";

export const MAX_RETENTION_DAYS = 365;
export const MAX_RETENTION_COUNT = 1_000_000;
export const MAX_BODY_BYTES = 8_388_608;

/** A limit that can be off: "keep all", or a whole number typed in a box. */
export type Limit = { keepAll: boolean; value: string };

export function limitOf(stored: number | null | undefined): Limit {
  return stored == null ? { keepAll: true, value: "" } : { keepAll: false, value: String(stored) };
}

/** A whole number of 1 to 9 digits, or undefined for anything else (signs, decimals, spaces, empty). */
export function wholeNumber(text: string): number | undefined {
  return /^\d{1,9}$/.test(text.trim()) ? Number(text.trim()) : undefined;
}

export function inRange(text: string, max: number): boolean {
  const n = wholeNumber(text);
  return n !== undefined && n >= 1 && n <= max;
}

export const limitValid = (limit: Limit, max: number) => limit.keepAll || inRange(limit.value, max);

/** What `feeds.update` takes: null keeps all, a number sets the limit. */
export const limitBody = (limit: Limit): number | null =>
  limit.keepAll ? null : (wholeNumber(limit.value) ?? null);

export function sameLimit(a: Limit, b: Limit): boolean {
  return a.keepAll ? b.keepAll : !b.keepAll && wholeNumber(a.value) === wholeNumber(b.value);
}

export type EventIdDraft = { kind: "none" | "header" | "pointer"; value: string };

export function eventIdOf(source: Feed["event_id_from"]): EventIdDraft {
  if (!source) return { kind: "none", value: "" };
  return "header" in source
    ? { kind: "header", value: source.header }
    : { kind: "pointer", value: source.pointer };
}

const HEADER_NAME = /^[A-Za-z0-9!#$%&'*+.^_`|~-]+$/;

/** The server's rules: a header name, or a JSON pointer that starts with `/`. */
export function eventIdValid(draft: EventIdDraft): boolean {
  const value = draft.value.trim();
  if (draft.kind === "none") return true;
  return draft.kind === "header" ? HEADER_NAME.test(value) : value.startsWith("/");
}

/** The request field for a draft: `null` clears the source. */
export function eventIdBody(draft: EventIdDraft): { header: string } | { pointer: string } | null {
  const value = draft.value.trim();
  if (draft.kind === "header") return { header: value };
  return draft.kind === "pointer" ? { pointer: value } : null;
}

/** Equal sources; "Not set" ignores whatever text is left in the disabled input. */
export const sameEventId = (a: EventIdDraft, b: EventIdDraft) =>
  a.kind === b.kind && (a.kind === "none" || a.value.trim() === b.value.trim());
