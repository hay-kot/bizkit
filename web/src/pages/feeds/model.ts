import type { FeedEvent, Verifier } from "./api";
import { presetInfo } from "./presets";

/** The verifier in a few words for a table: the provider's name, "None", or "HMAC" for a hand-made check. */
export function verifierLabel(verifier: Verifier): string {
  if (verifier.kind === "none") return "None";
  if (verifier.kind === "script") return "Script";
  if (verifier.preset) return presetInfo(verifier.preset)?.label ?? verifier.preset;
  return verifier.kind === "ed25519" ? "Ed25519" : "HMAC";
}

/** The names of the project secrets a verifier checks against. */
export function verifierSecrets(verifier: Verifier): string[] {
  if (verifier.kind === "none" || verifier.kind === "script") return [];
  return verifier.kind === "ed25519" ? verifier.public_keys : verifier.secrets;
}

function signatureHeader(verifier: Exclude<Verifier, { kind: "none" | "script" }>): string {
  switch (verifier.kind) {
    case "ed25519":
      return verifier.signature_header;
    case "hmac_template":
      return verifier.signature.header;
    default:
      return verifier.header;
  }
}

/** One sentence for the Setup tab. */
export function verifierSummary(verifier: Verifier): string {
  if (verifier.kind === "none") return "Deliveries are not verified. Anyone with the URL can post.";
  if (verifier.kind === "script") return "A script on the feeds.verify hook decides each delivery.";
  const header = signatureHeader(verifier);
  const names = verifierSecrets(verifier).join(", ");
  return `Each delivery must carry a valid ${header} header, signed with one of: ${names}.`;
}

/**
 * A shell loop that follows a feed with an API token in BIZKIT_TOKEN: it holds each read open for up to 25 s,
 * prints each event as one JSON line and carries `next_cursor` into the next read. A failed read waits 5 s.
 */
export function consumeLoop(origin: string, feedId: string): string {
  return [
    `url="${origin}/api/v1/feeds/${feedId}/events"`,
    "after=0",
    "while true; do",
    '  page=$(curl -sS --fail-with-body -H "Authorization: Bearer $BIZKIT_TOKEN" \\',
    '    "$url?after=$after&wait=25") || { sleep 5; continue; }',
    "  printf '%s\\n' \"$page\" | jq -c '.items[]'",
    "  after=$(printf '%s' \"$page\" | jq -r '.next_cursor')",
    "done",
  ].join("\n");
}

/** The name the events read goes by as an MCP tool: the operation id with `_` for `.`. */
export const MCP_TOOL = "feeds_events_list";

/** A client config for the server's MCP endpoint, which takes a bearer API token only. */
export function mcpConfig(origin: string): string {
  const config = {
    mcpServers: {
      bizkit: {
        type: "http",
        url: `${origin}/mcp`,
        headers: { Authorization: "Bearer <token>" },
      },
    },
  };
  return JSON.stringify(config, null, 2);
}

/** The arguments of one `feeds_events_list` call. The token supplies the workspace; a read holds for 10 s at most. */
export function mcpArguments(projectId: string, feedId: string): string {
  return JSON.stringify({ project_id: projectId, feed_id: feedId, after: 0, wait: 10 }, null, 2);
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

/** The stored headers as `[name, value]` pairs, sorted by name. */
export function headerEntries(headers: Record<string, string>): [string, string][] {
  return Object.entries(headers).toSorted(([a], [b]) => a.localeCompare(b));
}

/** The stored headers as `name: value` lines, sorted by name. */
export function headersText(headers: Record<string, string>): string {
  return headerEntries(headers)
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

/** The pasted `Name: value` lines as header pairs. Blank lines are skipped; a line with no colon is an error. */
export function parseHeaderLines(text: string): { headers: string[][] } | { problem: string } {
  const headers: string[][] = [];
  for (const [at, raw] of text.split("\n").entries()) {
    const line = raw.trim();
    if (line === "") continue;
    const colon = line.indexOf(":");
    if (colon < 1) return { problem: `Line ${at + 1} is not "Name: value".` };
    headers.push([line.slice(0, colon).trim(), line.slice(colon + 1).trim()]);
  }
  return { headers };
}

/** The refused-delivery reason test-verify gives, or the secret that vouched for the request. */
export function verifyAnswer(result: {
  ok: boolean;
  reason?: string | null;
  verified_by?: string | null;
}): string {
  if (result.ok)
    return `Accepted${result.verified_by ? `, verified by ${result.verified_by}` : ""}.`;
  return `Refused: ${result.reason ?? "no reason given"}`;
}
