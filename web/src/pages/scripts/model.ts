import type { HookInfo, RunStatus, ScriptRunSummary, ScriptSummary } from "../../api";

/** The scripts of one hook point. `hook` is undefined for a script whose point this server no longer has. */
export type Group = { id: string; hook: HookInfo | undefined; scripts: ScriptSummary[] };

/**
 * The scripts under their hook points, in the server's order for the points, then any script on an unknown
 * point at the end. A point with no script has no group.
 */
export function groupByHook(scripts: ScriptSummary[], hooks: HookInfo[]): Group[] {
  const groups: Group[] = hooks.map((hook) => ({ id: hook.id, hook, scripts: [] }));
  for (const script of scripts) {
    let group = groups.find((g) => g.id === script.hook);
    if (!group) {
      group = { id: script.hook, hook: undefined, scripts: [] };
      groups.push(group);
    }
    group.scripts.push(script);
  }
  return groups.filter((g) => g.scripts.length > 0);
}

export const EVERY = "*";

/** What a script runs for, in words: "Every form", "2 forms", or "Whole project" for a point with no target kind. */
export function targetsLabel(targets: string[], hook: HookInfo | undefined): string {
  const kind = hook?.target;
  if (!kind) return "Whole project";
  if (targets.includes(EVERY)) return `Every ${kind.noun}`;
  return `${targets.length} ${targets.length === 1 ? kind.noun : kind.plural}`;
}

/** How a point runs, in words: "In the request, 50 ms" or "In the background". */
export function kindWords(hook: HookInfo): string {
  if (hook.kind === "async") return "In the background";
  return hook.budget_ms ? `In the request, ${hook.budget_ms} ms` : "In the request";
}

export type Template = { id: string; label: string; source: string };

const SYNC_RETURNS: Record<string, string> = {
  "forms.pre_validate": '{ action: "accept" }',
  "feeds.verify": '{ accept: false, reason: "replace this with a check" }',
};

function minimal(hook: HookInfo): Template {
  if (hook.kind === "sync") {
    const returned = SYNC_RETURNS[hook.id] ?? "null";
    const source = ["export default function (input, ctx) {", `  return ${returned};`, "}", ""];
    return { id: "minimal", label: "Minimal", source: source.join("\n") };
  }
  const source = [
    "export default async function (input, ctx) {",
    '  ctx.log("received", Object.keys(input));',
    "}",
    "",
  ];
  return { id: "minimal", label: "Minimal", source: source.join("\n") };
}

/** The hook point that runs after a form takes a submission. */
export const FORM_SUBMISSION_HOOK = "forms.submission_created";

/** The secret the Discord template reads. */
export const DISCORD_SECRET = "DISCORD_WEBHOOK_URL";

/** The `text` line of the Discord template: the point's input as JSON, or a readable summary for a form submission. */
function discordText(hook: HookInfo): string[] {
  if (hook.id === FORM_SUBMISSION_HOOK) {
    return [
      "  const { form, submission } = input;",
      "  const fields = Object.entries(submission.data).map(",
      '    ([name, value]) => name + ": " + (Array.isArray(value) ? value.join(", ") : value),',
      "  );",
      '  const text = "New submission on " + form.name + "\\n" + fields.join("\\n");',
    ];
  }
  return [`  const text = ${JSON.stringify(`[${hook.id}] `)} + JSON.stringify(input);`];
}

function discord(hook: HookInfo): Template {
  const source = [
    "export default async function (input, ctx) {",
    `  const url = ctx.secrets.${DISCORD_SECRET};`,
    `  if (!url) throw new Error("Set the ${DISCORD_SECRET} secret first");`,
    ...discordText(hook),
    "  const res = await ctx.fetch(url, {",
    '    method: "POST",',
    '    headers: { "content-type": "application/json" },',
    "    body: JSON.stringify({ content: text.slice(0, 1900) }),",
    "  });",
    '  if (!res.ok) throw new Error("Discord answered " + res.status);',
    "}",
    "",
  ];
  return { id: "discord", label: "Post to a Discord webhook", source: source.join("\n") };
}

/** The starting sources for a point: the minimal one first, then the ones the point's caps allow. */
export function templatesFor(hook: HookInfo): Template[] {
  const list = [minimal(hook)];
  if (hook.kind === "async" && hook.caps.secrets && hook.caps.fetch) list.push(discord(hook));
  return list;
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

/** Whether the targets picked are allowed to save: "every" or at least one entity. */
export function validTargets(every: boolean, picked: string[]): boolean {
  return every || picked.length > 0;
}

/** The `targets` field for the API. */
export function targetsBody(every: boolean, picked: string[]): string[] {
  return every ? [EVERY] : picked;
}

/**
 * The scripts that run for one entity of a kind: on a point that targets the kind, and naming the entity or
 * every one of the kind.
 */
export function scriptsForEntity(
  scripts: ScriptSummary[],
  hooks: HookInfo[],
  kind: string,
  entityId: string,
): ScriptSummary[] {
  const points = new Set(hooks.filter((h) => h.target?.id === kind).map((h) => h.id));
  return scripts.filter(
    (s) => points.has(s.hook) && (s.targets.includes(EVERY) || s.targets.includes(entityId)),
  );
}
