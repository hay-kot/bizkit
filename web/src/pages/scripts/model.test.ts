import { describe, expect, test } from "bun:test";
import type { HookInfo, ScriptRunSummary, ScriptSummary } from "../../api";
import scriptsModule from "../../modules/scripts";
import {
  OWNER_KINDS,
  attemptWords,
  editorPath,
  formatDuration,
  hookCards,
  failureWords,
  kindWords,
  lastRunWhen,
  lastRunWords,
  outputText,
  ownerKindOf,
  scriptsTabPath,
  startName,
  templatesFor,
} from "./model";

const form = { id: "forms.form", noun: "form", plural: "forms" };
const feed = { id: "feeds.feed", noun: "feed", plural: "feeds" };

const hook = (over: Partial<HookInfo> & { id: string }): HookInfo => ({
  summary: "",
  kind: "async",
  caps: { secrets: true, fetch: true },
  sample: {},
  input: [],
  output: [],
  reference: { ctx: [], globals: [], limits: [] },
  target: form,
  ...over,
});

const script = (id: string, hookId: string, lastRun?: ScriptRunSummary): ScriptSummary => ({
  id,
  target_kind: "forms.form",
  target_id: "f1",
  hook: hookId,
  name: id,
  enabled: true,
  created_at: "2026-12-08T10:00:00Z",
  updated_at: "2026-12-08T10:00:00Z",
  last_run: lastRun ?? null,
});

const run = (status: ScriptRunSummary["status"]): ScriptRunSummary => ({
  id: "r1",
  script_id: "s1",
  cause: "event",
  status,
  attempt: 1,
  duration_ms: 5,
  created_at: "2026-12-08T10:00:00Z",
});

describe("hook cards", () => {
  const hooks = [hook({ id: "a.one" }), hook({ id: "b.two" })];

  test("there is one card per hook point, in the server's order, with or without a script", () => {
    const cards = hookCards(hooks, [script("s1", "b.two")]);
    expect(cards.map((c) => c.hook.id)).toEqual(["a.one", "b.two"]);
    expect(cards.map((c) => c.script?.id)).toEqual([undefined, "s1"]);
  });

  test("a script on a point this server no longer has gets no card", () => {
    const cards = hookCards(hooks, [script("s1", "gone.point")]);
    expect(cards.every((c) => c.script === undefined)).toBe(true);
  });

  test("the last run belongs to the card's script", () => {
    const [none, withScript] = hookCards(hooks, [script("s1", "b.two", run("timeout"))]);
    expect(lastRunWords(none!)).toBe("");
    expect(lastRunWords(withScript!)).toBe("timeout");
    const [, quiet] = hookCards(hooks, [script("s1", "b.two")]);
    expect(lastRunWords(quiet!)).toBe("No runs yet");
  });

  test("the card says when the last run was, and nothing before the first run", () => {
    const now = Date.parse("2026-12-08T10:05:00Z");
    const [none, ran] = hookCards(hooks, [script("s1", "b.two", run("ok"))]);
    expect(lastRunWhen(ran!, now)).toBe("5 minutes ago");
    expect(lastRunWhen(none!, now)).toBe("");
    const [, quiet] = hookCards(hooks, [script("s1", "b.two")]);
    expect(lastRunWhen(quiet!, now)).toBe("");
  });
});

describe("paths", () => {
  const at = { ws: "w1", p: "p1", id: "i 1" };

  test("the editor and the Scripts tab live under the item", () => {
    expect(editorPath("forms.form", at, "forms.pre_validate")).toBe(
      "/w/w1/p/p1/forms/i%201/scripts/forms.pre_validate",
    );
    expect(editorPath("feeds.feed", at, "feeds.verify", "shared-token")).toBe(
      "/w/w1/p/p1/feeds/i%201/scripts/feeds.verify?template=shared-token",
    );
    expect(scriptsTabPath("feeds.feed", at)).toBe("/w/w1/p/p1/feeds/i%201?tab=scripts.feed");
  });

  test("the tab link names the section the module registers", () => {
    const keys = (scriptsModule.entitySections ?? []).map((s) => `${s.kind}:${s.key}`);
    for (const [kind, { tab }] of Object.entries(OWNER_KINDS)) {
      expect(keys).toContain(`${kind}:${tab}`);
    }
  });

  test("the item kind comes from the route pattern", () => {
    expect(ownerKindOf("/w/:ws/p/:p/forms/:id/scripts/:hook")).toBe("forms.form");
    expect(ownerKindOf("/w/:ws/p/:p/feeds/:id/scripts/:hook")).toBe("feeds.feed");
    expect(ownerKindOf("/w/:ws/p/:p/secrets")).toBeUndefined();
  });
});

describe("labels", () => {
  test("point kinds, durations and attempts", () => {
    expect(kindWords(hook({ id: "x", kind: "sync", budget_ms: 50 }))).toBe("In the request, 50 ms");
    expect(kindWords(hook({ id: "x" }))).toBe("In the background");
    expect(failureWords(hook({ id: "x" }))).toBe("A failed run is retried.");
    expect(failureWords(hook({ id: "x", kind: "sync", on_failure: "closed" }))).toBe(
      "A failed run refuses the request.",
    );
    expect(failureWords(hook({ id: "x", kind: "sync", on_failure: "open" }))).toContain("go on");
    expect(formatDuration(12)).toBe("12 ms");
    expect(formatDuration(1400)).toBe("1.4 s");
    expect(formatDuration(15_000)).toBe("15 s");
    expect(attemptWords(null)).toBe("-");
    expect(attemptWords(2)).toBe("2");
    expect(outputText(undefined)).toBe("");
    expect(outputText({ a: 1 })).toBe('{\n  "a": 1\n}');
  });
});

/** Runs a template's source as the script would run: `export default` becomes a returned function. */
function load(source: string) {
  return new Function(source.replace("export default", "return"))() as (
    input: unknown,
    ctx: unknown,
  ) => unknown;
}

const POINTS = {
  "forms.pre_validate": hook({ id: "forms.pre_validate", kind: "sync", budget_ms: 50 }),
  "forms.submission_created": hook({ id: "forms.submission_created" }),
  "feeds.verify": hook({ id: "feeds.verify", kind: "sync", target: feed }),
  "feeds.event_received": hook({ id: "feeds.event_received", target: feed }),
};

describe("templates", () => {
  test("every point starts with a blank template that exports a default function", () => {
    for (const point of Object.values(POINTS)) {
      const [blank, ...rest] = templatesFor(point);
      expect(blank?.id).toBe("minimal");
      expect(blank?.source).toContain("export default");
      expect(rest.length).toBe(1);
      expect(() => load(blank!.source)).not.toThrow();
    }
    expect(templatesFor(hook({ id: "other.point" })).map((t) => t.id)).toEqual(["minimal"]);
  });

  test("blank sync templates start from a return their output shape accepts", () => {
    const [pre] = templatesFor(POINTS["forms.pre_validate"]);
    expect(pre?.source).toContain('action: "accept"');
    const [verify] = templatesFor(POINTS["feeds.verify"]);
    expect(verify?.source).toContain("accept: false");
  });

  test("a new script's name comes from its template", () => {
    const [blank, specific] = templatesFor(POINTS["forms.pre_validate"]);
    expect(startName(POINTS["forms.pre_validate"], blank!)).toBe("pre validate");
    expect(startName(POINTS["forms.pre_validate"], specific!)).toBe("Block words and links");
    const discord = templatesFor(POINTS["forms.submission_created"])[1];
    expect(startName(POINTS["forms.submission_created"], discord!)).toBe("Notify on Discord");
  });
});

describe("the forms Discord template", () => {
  const source = templatesFor(POINTS["forms.submission_created"])[1]?.source ?? "";

  test("posts the form name and the submitted fields as content", async () => {
    const posts: unknown[] = [];
    await load(source)(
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

  test("asks for the secret when it is missing", async () => {
    const failure = await Promise.resolve(
      load(source)({ form: {}, submission: { data: {} } }, { secrets: {} }),
    ).catch((error: Error) => error);
    expect((failure as Error).message).toContain("DISCORD_WEBHOOK_URL");
  });
});

describe("the feeds Discord template", () => {
  const source = templatesFor(POINTS["feeds.event_received"])[1]?.source ?? "";

  test("posts the feed name, the request line and the body", async () => {
    const posts: { url: string; body: unknown }[] = [];
    await load(source)(
      {
        feed: { id: "f", name: "Repo events" },
        event: { method: "POST", content_type: "application/json", body: '{"ref":"main"}' },
      },
      {
        secrets: { DISCORD_WEBHOOK_URL: "https://sink.test/x" },
        fetch: async (url: string, init: { body: string }) => {
          posts.push({ url, body: JSON.parse(init.body) });
          return { ok: true, status: 204 };
        },
      },
    );
    expect(posts).toEqual([
      {
        url: "https://sink.test/x",
        body: { content: 'New event on Repo events\nPOST (application/json)\n{"ref":"main"}' },
      },
    ]);
  });
});

describe("the pre_validate template", () => {
  const check = load(templatesFor(POINTS["forms.pre_validate"])[1]?.source ?? "") as (
    input: unknown,
  ) => unknown;

  test("rejects a message with a blocked word and names the field", () => {
    expect(check({ fields: { message: ["Try our Casino tonight"] } })).toEqual({
      action: "reject",
      errors: { message: ['Please take out "casino" and send it again'] },
    });
  });

  test("marks a submission with a link in any field as spam", () => {
    expect(check({ fields: { name: ["Ada"], note: ["see https://example.com"] } })).toEqual({
      action: "spam",
      reason: "link in note",
    });
  });

  test("accepts a plain submission, with or without a message", () => {
    const accept = { action: "accept" };
    expect(check({ fields: { message: ["Please call me back"] } })).toEqual(accept);
    expect(check({ fields: { name: ["Ada"] } })).toEqual(accept);
  });
});

describe("the feeds.verify template", () => {
  const verify = load(templatesFor(POINTS["feeds.verify"])[1]?.source ?? "");
  const request = (token?: string) => ({
    request: { headers: token === undefined ? {} : { "x-webhook-token": token } },
  });

  test("accepts the token the secret holds", () => {
    expect(verify(request("s3cret"), { secrets: { FEED_TOKEN: "s3cret" } })).toEqual({
      accept: true,
    });
  });

  test("refuses a wrong or missing token, and says so when the secret is not set", () => {
    const ctx = { secrets: { FEED_TOKEN: "s3cret" } };
    expect(verify(request("nope"), ctx)).toEqual({ accept: false, reason: "token does not match" });
    expect(verify(request(), ctx)).toEqual({ accept: false, reason: "token does not match" });
    expect(verify(request("x"), { secrets: {} })).toEqual({
      accept: false,
      reason: "Set the FEED_TOKEN secret first",
    });
  });
});
