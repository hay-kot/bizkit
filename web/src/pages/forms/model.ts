import type { Submission } from "../../api";

/** The form's address as a page can post to it: a bare path gets the origin the app is served from. */
export function absoluteEndpoint(endpoint: string, origin: string): string {
  return endpoint.startsWith("/") ? `${origin}${endpoint}` : endpoint;
}

const escapeAttribute = (value: string) =>
  value.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;");

/**
 * Ready-to-paste HTML for a contact form. The `_gotcha` input is the honeypot: people never see it, bots fill
 * it, and the server stores their post as spam.
 */
export function embedSnippet(action: string): string {
  return [
    `<form method="post" action="${escapeAttribute(action)}">`,
    '  <label>Name <input type="text" name="name" required></label>',
    '  <label>Email <input type="email" name="email" required></label>',
    '  <label>Message <textarea name="message" required></textarea></label>',
    '  <input type="text" name="_gotcha" tabindex="-1" autocomplete="off" aria-hidden="true"',
    '    style="position: absolute; left: -9999px;">',
    '  <button type="submit">Send</button>',
    "</form>",
    "",
  ].join("\n");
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
