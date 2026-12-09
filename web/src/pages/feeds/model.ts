import type { FeedEvent, Verifier } from "./api";

/** The verifier in one word for a table: "GitHub", "None", or "HMAC" for a hand-made signature check. */
export function verifierLabel(verifier: Verifier): string {
  if (verifier.kind === "none") return "None";
  return verifier.preset === "github" ? "GitHub" : "HMAC";
}

/** The names of the project secrets a verifier checks against. */
export function verifierSecrets(verifier: Verifier): string[] {
  return verifier.kind === "none" ? [] : verifier.secrets;
}

/** One sentence for the Setup tab. */
export function verifierSummary(verifier: Verifier): string {
  if (verifier.kind === "none") return "Deliveries are not verified. Anyone with the URL can post.";
  const header = verifier.header;
  const names = verifier.secrets.join(", ");
  return `Each delivery must carry a valid ${header} header, signed with one of: ${names}.`;
}

/** The curl command that reads a feed's events with an API token. */
export function consumeCommand(origin: string, feedId: string): string {
  return `curl -H "Authorization: Bearer <token>" ${origin}/api/v1/feeds/${feedId}/events?after=0`;
}

/** A body for the side panel: JSON pretty-printed, other text as sent, binary bodies noted. */
export function bodyText(event: Pick<FeedEvent, "body" | "body_encoding">): string {
  if (event.body_encoding === "base64") return `Binary body (base64):\n${event.body}`;
  if (event.body === "") return "Empty body.";
  try {
    return JSON.stringify(JSON.parse(event.body), null, 2);
  } catch {
    return event.body;
  }
}

/** The stored headers as `name: value` lines, sorted by name. */
export function headersText(headers: Record<string, string>): string {
  return Object.entries(headers)
    .toSorted(([a], [b]) => a.localeCompare(b))
    .map(([name, value]) => `${name}: ${value}`)
    .join("\n");
}

/** "Dec 8, 14:03:21" in the browser's time zone. */
export function receivedAt(at: string, timeZone?: string): string {
  const when = new Date(at);
  if (Number.isNaN(when.getTime())) return "";
  return new Intl.DateTimeFormat("en", {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
    timeZone,
  }).format(when);
}
