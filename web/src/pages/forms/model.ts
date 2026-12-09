import type { Submission, SubmissionStatus } from "../../api";

/** The form's address as a page can post to it: a bare path gets the origin the app is served from. */
export function absoluteEndpoint(endpoint: string, origin: string): string {
  return endpoint.startsWith("/") ? `${origin}${endpoint}` : endpoint;
}

/** A submitted value as text: a list reads comma-separated. */
export function valueText(value: Submission["data"][string]): string {
  return Array.isArray(value) ? value.join(", ") : value;
}

/** The first values of a submission on one line, cut to `max` characters. */
export function previewText(data: Submission["data"], max = 90): string {
  const text = Object.values(data).map(valueText).filter(Boolean).join(" / ");
  return text.length > max ? `${text.slice(0, max - 1)}...` : text;
}

/** The tab a `?tab=` names, if the form page has it; else the first. */
export function pickTab(value: string | null | undefined, ids: string[]): string {
  return ids.find((id) => id === value) ?? ids[0] ?? "";
}

/** Whether a redirect URL is empty or an absolute http(s) address, as the server checks it. */
export function validRedirect(text: string): boolean {
  const value = text.trim();
  if (value === "") return true;
  if (value.length > 2000) return false;
  try {
    const url = new URL(value);
    return url.protocol === "http:" || url.protocol === "https:";
  } catch {
    return false;
  }
}

/** The CSV export for a status: a plain link, since the session cookie authorizes it and the server sets the filename. */
export function exportPath(ws: string, p: string, form: string, status: SubmissionStatus): string {
  const enc = encodeURIComponent;
  return `/m/forms/workspaces/${enc(ws)}/projects/${enc(p)}/forms/${enc(form)}/export.csv?status=${status}`;
}

/** The most the server takes for the minimum fill time. */
export const MAX_FILL_SECONDS = 600;

/** Milliseconds as the seconds a person types: "2" or "1.5". */
export function fillSeconds(ms: number): string {
  return String(ms / 1000);
}

/** Whether the text is a number of seconds from 0 to 600, in steps of a millisecond at most. */
export function validFillSeconds(text: string): boolean {
  const value = text.trim();
  if (!/^\d+(\.\d{1,3})?$/.test(value)) return false;
  return Number(value) <= MAX_FILL_SECONDS;
}

/** Seconds as the server's milliseconds. */
export function fillMs(text: string): number {
  return Math.round(Number(text.trim()) * 1000);
}
