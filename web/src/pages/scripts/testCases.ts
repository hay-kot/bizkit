import type { CaseResult, HookInfo, TestCase } from "../../api";

/** A test case as the editor holds it: the JSON parts stay text until the case is saved or run. */
export type DraftCase = {
  /** Identifies the row while its name changes. Not saved. */
  key: string;
  name: string;
  input: string;
  expect: "any" | "output";
  output: string;
  logsContain: string;
  /** Empty means no canned reply: the run answers 200 with an empty body. */
  fetchStatus: string;
  fetchBody: string;
  /** A JSON object of test secrets by name, or empty for none. */
  secrets: string;
};

let counter = 0;
const nextKey = () => `case-${(counter += 1)}`;

const pretty = (value: unknown) => JSON.stringify(value ?? null, null, 2);

export function fromSaved(saved: TestCase): DraftCase {
  const expectsOutput = saved.expect?.kind === "output";
  return {
    key: nextKey(),
    name: saved.name,
    input: pretty(saved.input),
    expect: expectsOutput ? "output" : "any",
    output: saved.expect?.kind === "output" ? pretty(saved.expect.output) : "null",
    logsContain: saved.logs_contain ?? "",
    fetchStatus: saved.fetch_reply ? String(saved.fetch_reply.status) : "",
    fetchBody: saved.fetch_reply?.body ?? "",
    secrets: saved.secrets && Object.keys(saved.secrets).length > 0 ? pretty(saved.secrets) : "",
  };
}

/** A new case on `hook`, named so it does not clash with `taken`, with the point's sample as its input. */
export function blankCase(hook: HookInfo, taken: string[]): DraftCase {
  let n = taken.length + 1;
  while (taken.includes(`Case ${n}`)) n += 1;
  return {
    key: nextKey(),
    name: `Case ${n}`,
    input: pretty(hook.sample),
    expect: "any",
    output: "null",
    logsContain: "",
    fetchStatus: "",
    fetchBody: "",
    secrets: "",
  };
}

function parseJson(text: string, what: string): { value: unknown } | { error: string } {
  try {
    return { value: JSON.parse(text) };
  } catch {
    return { error: `${what} is not valid JSON` };
  }
}

/** The case in the API's shape, or the first thing wrong with it, in words. */
export function toSaved(draft: DraftCase): { saved: TestCase } | { error: string } {
  const name = draft.name.trim();
  if (!name) return { error: "A case needs a name" };
  const input = parseJson(draft.input, `The input of ${name}`);
  if ("error" in input) return input;
  const saved: TestCase = { name, input: input.value };
  if (draft.expect === "output") {
    const output = parseJson(draft.output, `The expected output of ${name}`);
    if ("error" in output) return output;
    saved.expect = { kind: "output", output: output.value };
  }
  if (draft.logsContain) saved.logs_contain = draft.logsContain;
  if (draft.fetchStatus.trim() || draft.fetchBody) {
    const status = draft.fetchStatus.trim() ? Number(draft.fetchStatus) : 200;
    if (!Number.isInteger(status) || status < 100 || status > 599) {
      return { error: `The fetch status of ${name} must be 100 to 599` };
    }
    saved.fetch_reply = { status, body: draft.fetchBody };
  }
  if (draft.secrets.trim()) {
    const secrets = parseJson(draft.secrets, `The test secrets of ${name}`);
    if ("error" in secrets) return secrets;
    const object = secrets.value;
    const strings =
      typeof object === "object" &&
      object !== null &&
      !Array.isArray(object) &&
      Object.values(object).every((value) => typeof value === "string");
    if (!strings) return { error: `The test secrets of ${name} must be an object of strings` };
    saved.secrets = object as Record<string, string>;
  }
  return { saved };
}

/** The cases in the API's shape, or the first problem: a bad case or a repeated name. */
export function toSavedList(drafts: DraftCase[]): { cases: TestCase[] } | { error: string } {
  const cases: TestCase[] = [];
  const seen = new Set<string>();
  for (const draft of drafts) {
    const done = toSaved(draft);
    if ("error" in done) return done;
    const folded = done.saved.name.toLowerCase();
    if (seen.has(folded)) return { error: `Two cases are named ${done.saved.name}` };
    seen.add(folded);
    cases.push(done.saved);
  }
  return { cases };
}

/** Whether two lists hold the same cases, ignoring row keys. */
export function sameCases(a: DraftCase[], b: DraftCase[]): boolean {
  const bare = (list: DraftCase[]) => JSON.stringify(list.map(({ key: _key, ...rest }) => rest));
  return bare(a) === bare(b);
}

export const OUTCOME_WORDS: Record<CaseResult["outcome"], string> = {
  pass: "Pass",
  fail: "Fail",
  error: "Error",
};

/** A recorded fetch call as plain text: the request line, its headers, then the body. */
export function fetchCallText(call: CaseResult["fetch_calls"][number]): string {
  const headers = Object.entries(call.headers).map(([name, value]) => `${name}: ${value}`);
  const lines = [`${call.method} ${call.url}`, ...headers];
  return call.body ? `${lines.join("\n")}\n\n${call.body}` : lines.join("\n");
}
