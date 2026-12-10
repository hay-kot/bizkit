import type { HookInfo, RunStatus, ScriptRunSummary, ScriptSummary } from "../../api";
import { formatAgo } from "../../format";

/** One hook point of an item's kind, with the item's script on it, if any, and that script's latest run. */
export type HookCard = {
  hook: HookInfo;
  script: ScriptSummary | undefined;
  lastRun: ScriptRunSummary | undefined;
};

/** One card per hook point, in the server's order. */
export function hookCards(hooks: HookInfo[], scripts: ScriptSummary[]): HookCard[] {
  return hooks.map((hook) => {
    const script = scripts.find((s) => s.hook === hook.id);
    return { hook, script, lastRun: script?.last_run ?? undefined };
  });
}

/** The latest run's outcome in words, for a card. Empty when the card has no script. */
export function lastRunWords(card: HookCard): string {
  if (!card.script) return "";
  return card.lastRun ? STATUS_WORDS[card.lastRun.status] : "No runs yet";
}

/** When the latest run was, such as "5 minutes ago". Empty when the script has not run. */
export function lastRunWhen(card: HookCard, now: number = Date.now()): string {
  return card.lastRun ? formatAgo(card.lastRun.created_at, now) : "";
}

/** What an item kind looks like in the UI: its URL segment and the key of its Scripts tab. */
export const OWNER_KINDS = {
  "forms.form": { segment: "forms", tab: "scripts.form", noun: "form" },
  "feeds.feed": { segment: "feeds", tab: "scripts.feed", noun: "feed" },
} as const;
export type OwnerKind = keyof typeof OWNER_KINDS;

export function isOwnerKind(kind: string): kind is OwnerKind {
  return Object.hasOwn(OWNER_KINDS, kind);
}

type ItemAt = { ws: string; p: string; id: string };

const enc = encodeURIComponent;

/** The item's page, opened on its Scripts tab. */
export function scriptsTabPath(kind: OwnerKind, at: ItemAt): string {
  const { segment, tab } = OWNER_KINDS[kind];
  return `/w/${enc(at.ws)}/p/${enc(at.p)}/${segment}/${enc(at.id)}?tab=${enc(tab)}`;
}

/** The editor for the item's script on one hook point; `template` picks the starting source of a new one. */
export function editorPath(kind: OwnerKind, at: ItemAt, hook: string, template?: string): string {
  const { segment } = OWNER_KINDS[kind];
  const base = `/w/${enc(at.ws)}/p/${enc(at.p)}/${segment}/${enc(at.id)}/scripts/${enc(hook)}`;
  return template ? `${base}?template=${enc(template)}` : base;
}

/** The item kind a route pattern such as `/w/:ws/p/:p/feeds/:id/scripts/:hook` belongs to. */
export function ownerKindOf(pattern: string): OwnerKind | undefined {
  const segment = pattern.split("/").filter(Boolean)[4];
  return (Object.keys(OWNER_KINDS) as OwnerKind[]).find((k) => OWNER_KINDS[k].segment === segment);
}

/** How a point runs, in words: "In the request, 50 ms" or "In the background". */
export function kindWords(hook: HookInfo): string {
  if (hook.kind === "async") return "In the background";
  return hook.budget_ms ? `In the request, ${hook.budget_ms} ms` : "In the request";
}

/** What a failed run means on a point, in words. */
export function failureWords(hook: HookInfo): string {
  if (hook.kind === "async") return "A failed run is retried.";
  if (hook.on_failure === "closed") return "A failed run refuses the request.";
  return "A failed run lets the request go on as if no script ran.";
}

export type Template = { id: string; label: string; source: string };

/** The hook point that runs after a form takes a submission. */
export const FORM_SUBMISSION_HOOK = "forms.submission_created";

/** The id of the Discord templates. */
export const DISCORD_TEMPLATE = "discord";

/** The secret the Discord templates read. */
export const DISCORD_SECRET = "DISCORD_WEBHOOK_URL";

/** The secret the shared-token verify template compares the header with. */
export const TOKEN_SECRET = "FEED_TOKEN";

const SYNC_RETURNS: Record<string, string> = {
  "forms.pre_validate": '{ action: "accept" }',
  "feeds.verify": '{ accept: false, reason: "replace this with a check" }',
};

function blank(hook: HookInfo): Template {
  const label = "Blank";
  if (hook.kind === "sync") {
    const returned = SYNC_RETURNS[hook.id] ?? "null";
    const source = ["export default function (input, ctx) {", `  return ${returned};`, "}", ""];
    return { id: "minimal", label, source: source.join("\n") };
  }
  const source = [
    "export default async function (input, ctx) {",
    '  ctx.log("received", Object.keys(input));',
    "}",
    "",
  ];
  return { id: "minimal", label, source: source.join("\n") };
}

/** A Discord post whose `text` the point-specific lines build from `input`. */
function discord(textLines: string[]): Template {
  const source = [
    "export default async function (input, ctx) {",
    `  const url = ctx.secrets.${DISCORD_SECRET};`,
    `  if (!url) throw new Error("Set the ${DISCORD_SECRET} secret first");`,
    ...textLines,
    "  const res = await ctx.fetch(url, {",
    '    method: "POST",',
    '    headers: { "content-type": "application/json" },',
    "    body: JSON.stringify({ content: text.slice(0, 1900) }),",
    "  });",
    '  if (!res.ok) throw new Error("Discord answered " + res.status);',
    "}",
    "",
  ];
  return { id: DISCORD_TEMPLATE, label: "Notify on Discord", source: source.join("\n") };
}

const SUBMISSION_DISCORD = discord([
  "  const { form, submission } = input;",
  "  const fields = Object.entries(submission.data).map(",
  '    ([name, value]) => name + ": " + (Array.isArray(value) ? value.join(", ") : value),',
  "  );",
  '  const text = "New submission on " + form.name + "\\n" + fields.join("\\n");',
]);

const EVENT_DISCORD = discord([
  "  const { feed, event } = input;",
  '  const type = event.content_type ? " (" + event.content_type + ")" : "";',
  '  const text = "New event on " + feed.name + "\\n" + event.method + type + "\\n" + event.body;',
]);

const BLOCK_WORDS: Template = {
  id: "block-words",
  label: "Block words and links",
  source: [
    'const BLOCKED = ["casino", "free money"];',
    "",
    "export default function (input) {",
    '  const message = (input.fields.message ?? []).join(" ").toLowerCase();',
    "  const word = BLOCKED.find((w) => message.includes(w));",
    "  if (word) {",
    "    return {",
    '      action: "reject",',
    '      errors: { message: ["Please take out \\"" + word + "\\" and send it again"] },',
    "    };",
    "  }",
    "  for (const [name, values] of Object.entries(input.fields)) {",
    "    if (values.some((value) => /https?:\\/\\//i.test(value))) {",
    '      return { action: "spam", reason: "link in " + name };',
    "    }",
    "  }",
    '  return { action: "accept" };',
    "}",
    "",
  ].join("\n"),
};

const SHARED_TOKEN: Template = {
  id: "shared-token",
  label: "Check a shared token header",
  source: [
    "export default function (input, ctx) {",
    `  const expected = ctx.secrets.${TOKEN_SECRET};`,
    `  if (!expected) return { accept: false, reason: "Set the ${TOKEN_SECRET} secret first" };`,
    '  if (input.request.headers["x-webhook-token"] !== expected) {',
    '    return { accept: false, reason: "token does not match" };',
    "  }",
    "  return { accept: true };",
    "}",
    "",
  ].join("\n"),
};

const SPECIFIC: Record<string, Template> = {
  "forms.submission_created": SUBMISSION_DISCORD,
  "forms.pre_validate": BLOCK_WORDS,
  "feeds.event_received": EVENT_DISCORD,
  "feeds.verify": SHARED_TOKEN,
};

/** The starting sources for a point: the blank one first, then the one written for the point. */
export function templatesFor(hook: HookInfo): Template[] {
  const specific = SPECIFIC[hook.id];
  return specific ? [blank(hook), specific] : [blank(hook)];
}

/** The name a new script starts with: its template's, or the hook point's last word for a blank one. */
export function startName(hook: HookInfo, template: Template): string {
  return template.id === "minimal"
    ? hook.id.split(".").pop()!.replaceAll("_", " ")
    : template.label;
}

/** "Plain name" of a run's status for the table: the API word, as a short sentence word. */
export const STATUS_WORDS: Record<RunStatus, string> = {
  ok: "ok",
  error: "error",
  timeout: "timeout",
  invalid_output: "invalid output",
  busy: "busy",
};

/** "12 ms", "1.4 s". */
export function formatDuration(ms: number): string {
  if (ms < 1000) return `${Math.max(0, Math.round(ms))} ms`;
  return `${(ms / 1000).toFixed(ms < 10_000 ? 1 : 0)} s`;
}

/** What started a run, in words. */
export function causeWords(cause: ScriptRunSummary["cause"]): string {
  return { sync: "Request", event: "Event", test: "Test" }[cause];
}

/** The attempt of a run caused by an event, or a dash. */
export function attemptWords(attempt: number | null | undefined): string {
  return attempt === null || attempt === undefined ? "-" : String(attempt);
}

/** A run's output as text: JSON, indented; empty when the script returned nothing. */
export function outputText(output: unknown): string {
  return output === undefined || output === null ? "" : JSON.stringify(output, null, 2);
}
