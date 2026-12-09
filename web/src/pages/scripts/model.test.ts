import { describe, expect, test } from "bun:test";
import type { HookInfo, ScriptSummary } from "../../api";
import {
  attemptWords,
  formatDuration,
  groupByHook,
  kindWords,
  outputText,
  targetsBody,
  targetsLabel,
  templatesFor,
  scriptsForEntity,
  validTargets,
} from "./model";

const hook = (over: Partial<HookInfo> & { id: string }): HookInfo => ({
  summary: "",
  kind: "async",
  caps: { secrets: true, fetch: true },
  sample: {},
  ...over,
});

const script = (id: string, hookId: string, targets = ["*"]): ScriptSummary => ({
  id,
  hook: hookId,
  name: id,
  enabled: true,
  targets,
  created_at: "2026-12-08T10:00:00Z",
  updated_at: "2026-12-08T10:00:00Z",
});

const form = { id: "forms.form", noun: "form", plural: "forms" };

describe("grouping", () => {
  const hooks = [hook({ id: "a.one" }), hook({ id: "b.two" })];

  test("groups follow the server's order for points and skip empty ones", () => {
    const groups = groupByHook([script("s1", "b.two"), script("s2", "b.two")], hooks);
    expect(groups.map((g) => g.id)).toEqual(["b.two"]);
    expect(groups[0]?.scripts.map((s) => s.id)).toEqual(["s1", "s2"]);
    expect(groups[0]?.hook?.id).toBe("b.two");
  });

  test("a script on an unknown point still shows, last", () => {
    const groups = groupByHook([script("s1", "gone.point"), script("s2", "a.one")], hooks);
    expect(groups.map((g) => g.id)).toEqual(["a.one", "gone.point"]);
    expect(groups[1]?.hook).toBeUndefined();
  });
});

describe("labels", () => {
  test("targets read as every, a count or the whole project", () => {
    const forms = hook({ id: "forms.x", target: form });
    expect(targetsLabel(["*"], forms)).toBe("Every form");
    expect(targetsLabel(["a"], forms)).toBe("1 form");
    expect(targetsLabel(["a", "b"], forms)).toBe("2 forms");
    expect(targetsLabel(["*"], hook({ id: "test.event" }))).toBe("Whole project");
  });

  test("point kinds, durations and attempts", () => {
    expect(kindWords(hook({ id: "x", kind: "sync", budget_ms: 50 }))).toBe("In the request, 50 ms");
    expect(kindWords(hook({ id: "x" }))).toBe("In the background");
    expect(formatDuration(12)).toBe("12 ms");
    expect(formatDuration(1400)).toBe("1.4 s");
    expect(formatDuration(15_000)).toBe("15 s");
    expect(attemptWords(null)).toBe("-");
    expect(attemptWords(2)).toBe("2");
    expect(outputText(undefined)).toBe("");
    expect(outputText({ a: 1 })).toBe('{\n  "a": 1\n}');
  });
});

describe("templates", () => {
  test("every point has a minimal template that exports a default function", () => {
    for (const kind of ["sync", "async"] as const) {
      const [minimal] = templatesFor(hook({ id: "x.y", kind }));
      expect(minimal?.id).toBe("minimal");
      expect(minimal?.source).toContain("export default");
    }
  });

  test("sync points start from a return their output shape accepts", () => {
    const [pre] = templatesFor(hook({ id: "forms.pre_validate", kind: "sync" }));
    expect(pre?.source).toContain('action: "accept"');
    const [verify] = templatesFor(hook({ id: "feeds.verify", kind: "sync" }));
    expect(verify?.source).toContain("accept: false");
  });

  test("the Discord template needs secrets and fetch on an async point", () => {
    const ids = (h: HookInfo) => templatesFor(h).map((t) => t.id);
    expect(ids(hook({ id: "test.event" }))).toEqual(["minimal", "discord"]);
    expect(ids(hook({ id: "x", caps: { secrets: true, fetch: false } }))).toEqual(["minimal"]);
    expect(ids(hook({ id: "x", kind: "sync" }))).toEqual(["minimal"]);
  });

  test("the Discord template reads the secret and posts the input as content", () => {
    const discord = templatesFor(hook({ id: "test.event" })).find((t) => t.id === "discord");
    expect(discord?.source).toContain("ctx.secrets.DISCORD_WEBHOOK_URL");
    expect(discord?.source).toContain('"content-type": "application/json"');
    expect(discord?.source).toContain("await ctx.fetch(url");
    expect(discord?.source).toContain('"[test.event] "');
    expect(discord?.source).toContain("JSON.stringify({ content:");
  });
});

describe("the forms Discord template", () => {
  const point = hook({ id: "forms.submission_created", target: form });
  const source = templatesFor(point).find((t) => t.id === "discord")?.source ?? "";

  test("summarizes the form name and the submitted fields", () => {
    expect(source).toContain("form.name");
    expect(source).toContain("Object.entries(submission.data)");
    expect(source).toContain("JSON.stringify({ content:");
    expect(source).not.toContain("JSON.stringify(input)");
  });

  test("is valid JavaScript that builds the content", async () => {
    const posts: unknown[] = [];
    const run = new Function(source.replace("export default", "return"))() as (
      input: unknown,
      ctx: unknown,
    ) => Promise<void>;
    await run(
      {
        form: { id: "f", name: "Contact" },
        submission: { id: "s", data: { a: "x", b: ["y", "z"] } },
      },
      {
        secrets: { DISCORD_WEBHOOK_URL: "https://sink.test/x" },
        fetch: async (_url: string, init: { body: string }) => {
          posts.push(JSON.parse(init.body));
          return { ok: true, status: 204 };
        },
      },
    );
    expect(posts).toEqual([{ content: "New submission on Contact\na: x\nb: y, z" }]);
  });
});

describe("scripts for one entity", () => {
  const hooks = [hook({ id: "forms.a", target: form }), hook({ id: "test.event" })];
  test("keeps scripts on the kind that name the entity or every one", () => {
    const list = [
      script("every", "forms.a"),
      script("mine", "forms.a", ["f1"]),
      script("other", "forms.a", ["f2"]),
      script("event", "test.event"),
    ];
    expect(scriptsForEntity(list, hooks, "forms.form", "f1").map((s) => s.id)).toEqual([
      "every",
      "mine",
    ]);
  });
});

describe("targets", () => {
  test("every, or at least one picked", () => {
    expect(validTargets(true, [])).toBe(true);
    expect(validTargets(false, [])).toBe(false);
    expect(validTargets(false, ["a"])).toBe(true);
    expect(targetsBody(true, ["a"])).toEqual(["*"]);
    expect(targetsBody(false, ["a"])).toEqual(["a"]);
  });
});
