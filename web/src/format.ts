const DATE = (timeZone?: string) =>
  new Intl.DateTimeFormat("en", { year: "numeric", month: "short", day: "numeric", timeZone });

/** "Dec 8, 2026" for an RFC 3339 time; an empty string for nothing. */
export function formatDate(at: string | null | undefined, timeZone?: string): string {
  if (!at) return "";
  const when = new Date(at);
  return Number.isNaN(when.getTime()) ? "" : DATE(timeZone).format(when);
}

/** When a token or invite stops working: a date, or "Never". */
export function formatExpiry(at: string | null | undefined, timeZone?: string): string {
  return at ? formatDate(at, timeZone) : "Never";
}

/** "1 of 3 used" for an invite. */
export function formatUses(uses: number, max: number): string {
  return `${uses} of ${max} used`;
}

/** How long ago, in the largest whole unit: "just now", "5 minutes ago", "3 days ago". */
export function formatAgo(at: string | null | undefined, now: number = Date.now()): string {
  if (!at) return "Never";
  const secs = Math.max(0, Math.round((now - new Date(at).getTime()) / 1000));
  const unit = (n: number, name: string) => `${n} ${name}${n === 1 ? "" : "s"} ago`;
  if (secs < 60) return "just now";
  if (secs < 3600) return unit(Math.floor(secs / 60), "minute");
  if (secs < 86_400) return unit(Math.floor(secs / 3600), "hour");
  return unit(Math.floor(secs / 86_400), "day");
}

const BROWSERS: [RegExp, string][] = [
  [/Edg\//, "Edge"],
  [/Firefox\//, "Firefox"],
  [/Chrome\//, "Chrome"],
  [/Safari\//, "Safari"],
];
const SYSTEMS: [RegExp, string][] = [
  [/iPhone|iPad/, "iOS"],
  [/Android/, "Android"],
  [/Mac OS X|Macintosh/, "macOS"],
  [/Windows/, "Windows"],
  [/Linux/, "Linux"],
];

/** "Chrome on macOS" from a user agent string; "Unknown device" when it says nothing useful. */
export function describeAgent(agent: string | null | undefined): string {
  if (!agent) return "Unknown device";
  const browser = BROWSERS.find(([pattern]) => pattern.test(agent))?.[1];
  const system = SYSTEMS.find(([pattern]) => pattern.test(agent))?.[1];
  if (browser && system) return `${browser} on ${system}`;
  return browser ?? system ?? "Unknown device";
}

/** A role as a sentence word. */
export const roleWords = (role: "admin" | "member") => (role === "admin" ? "Admin" : "Member");

/** "Dec 8, 14:03:21" in the browser's time zone. */
export function formatTime(at: string, timeZone?: string): string {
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
