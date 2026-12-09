import { describe, expect, test } from "bun:test";
import type { HookInfo } from "../../api";
import { blankCase, fetchCallText, fromSaved, sameCases, toSaved, toSavedList } from "./testCases";

const hook = { sample: { form: { id: "f1" } } } as unknown as HookInfo;

describe("test case drafts", () => {
  test("a blank case starts from the sample and takes a free name", () => {
    const first = blankCase(hook, []);
    expect(first.name).toBe("Case 1");
    expect(JSON.parse(first.input)).toEqual({ form: { id: "f1" } });
    expect(blankCase(hook, ["Case 2"]).name).toBe("Case 3");
  });

  test("a saved case round-trips through its draft", () => {
    const saved = {
      name: "rejects",
      input: { a: 1 },
      expect: { kind: "output" as const, output: { action: "reject" } },
      logs_contain: "seen",
      fetch_reply: { status: 201, body: "ok" },
      secrets: { TOKEN: "https://x.test/hook" },
    };
    expect(toSaved(fromSaved(saved))).toEqual({ saved });
    const plain = { name: "plain", input: null };
    expect(toSaved(fromSaved(plain))).toEqual({ saved: plain });
  });

  test("bad JSON, empty names and bad statuses say what is wrong", () => {
    const draft = fromSaved({ name: "x", input: {} });
    expect(toSaved({ ...draft, input: "{" })).toEqual({
      error: "The input of x is not valid JSON",
    });
    expect(toSaved({ ...draft, name: " " })).toEqual({ error: "A case needs a name" });
    expect(toSaved({ ...draft, expect: "output", output: "nope" })).toEqual({
      error: "The expected output of x is not valid JSON",
    });
    expect(toSaved({ ...draft, fetchStatus: "99" })).toEqual({
      error: "The fetch status of x must be 100 to 599",
    });
    expect(toSaved({ ...draft, secrets: "[]" })).toEqual({
      error: "The test secrets of x must be an object of strings",
    });
    expect(toSaved({ ...draft, secrets: '{"A":1}' })).toEqual({
      error: "The test secrets of x must be an object of strings",
    });
    expect(toSaved({ ...draft, fetchBody: "hi" })).toEqual({
      saved: { name: "x", input: {}, fetch_reply: { status: 200, body: "hi" } },
    });
  });

  test("a list refuses a repeated name, whatever its case", () => {
    const a = fromSaved({ name: "Same", input: 1 });
    const b = fromSaved({ name: "same", input: 2 });
    expect(toSavedList([a, b])).toEqual({ error: "Two cases are named same" });
    expect("cases" in toSavedList([a])).toBe(true);
  });

  test("lists compare without their row keys", () => {
    const a = fromSaved({ name: "a", input: 1 });
    expect(sameCases([a], [fromSaved({ name: "a", input: 1 })])).toBe(true);
    expect(sameCases([a], [{ ...a, name: "b" }])).toBe(false);
  });

  test("a fetch call reads as a request", () => {
    const call = { method: "POST", url: "https://x.test/a", headers: { b: "2" }, body: "{}" };
    expect(fetchCallText(call)).toBe("POST https://x.test/a\nb: 2\n\n{}");
    expect(fetchCallText({ ...call, body: "" })).toBe("POST https://x.test/a\nb: 2");
  });
});
