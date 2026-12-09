import { describe, expect, test } from "bun:test";
import type { Verifier } from "./api";
import {
  type Draft,
  draftOf,
  draftProblem,
  sameDraft,
  secretsAfterSwitch,
  suggestedSecrets,
  verifierInput,
} from "./draft";
import { PRESETS, presetHint } from "./presets";

describe("the verifier draft", () => {
  test("builds the request body", () => {
    expect(verifierInput({ choice: "none", secrets: [] })).toEqual({ kind: "none" });
    expect(verifierInput({ choice: "script", secrets: ["IGNORED"] })).toEqual({ kind: "script" });
    expect(verifierInput({ choice: "stripe", secrets: [" STRIPE_KEY ", "", "OLD"] })).toEqual({
      preset: "stripe",
      secrets: ["STRIPE_KEY", "OLD"],
    });
  });

  test("a provider needs valid, distinct secret names", () => {
    expect(draftProblem({ choice: "github", secrets: [""] })).toContain("at least one");
    expect(draftProblem({ choice: "github", secrets: ["1BAD"] })).toContain("1BAD");
    expect(draftProblem({ choice: "github", secrets: ["A", "A"] })).toContain("once");
    expect(draftProblem({ choice: "github", secrets: ["A", "B"] })).toBeUndefined();
    expect(draftProblem({ choice: "script", secrets: [] })).toBeUndefined();
    expect(draftProblem({ choice: "none", secrets: [] })).toBeUndefined();
  });

  test("reads a stored verifier back", () => {
    const github: Verifier = {
      kind: "hmac_body",
      algorithm: "sha256",
      encoding: "hex",
      header: "X-Hub-Signature-256",
      prefix: "sha256=",
      preset: "github",
      secrets: ["A", "B"],
    };
    expect(draftOf(github)).toEqual({ choice: "github", secrets: ["A", "B"] });
    expect(draftOf({ kind: "none" })).toEqual({ choice: "none", secrets: [] });
    expect(draftOf({ kind: "script" })).toEqual({ choice: "script", secrets: [] });
    expect(draftOf({ ...github, preset: null })).toBeUndefined();
  });

  test("compares drafts by choice and named secrets", () => {
    const a = { choice: "github" as const, secrets: ["A", " "] };
    expect(sameDraft(a, { choice: "github", secrets: ["A"] })).toBe(true);
    expect(sameDraft(a, { choice: "github", secrets: ["B"] })).toBe(false);
    expect(sameDraft(a, { choice: "slack", secrets: ["A"] })).toBe(false);
  });
});

describe("the suggested secrets", () => {
  const known = ["GITHUB_WEBHOOK_SECRET", "STRIPE_WEBHOOK_SECRET"];

  test("a provider starts with a project secret of its own, never another provider's", () => {
    expect(suggestedSecrets("stripe", known)).toEqual(["STRIPE_WEBHOOK_SECRET"]);
    expect(suggestedSecrets("slack", known)).toEqual([""]);
    expect(suggestedSecrets("script", known)).toEqual([]);
  });

  test("a switch replaces a suggestion but keeps what was typed", () => {
    const suggested: Draft = { choice: "github", secrets: ["GITHUB_WEBHOOK_SECRET"] };
    expect(secretsAfterSwitch(suggested, "stripe", known)).toEqual(["STRIPE_WEBHOOK_SECRET"]);
    const blank: Draft = { choice: "slack", secrets: [""] };
    expect(secretsAfterSwitch(blank, "github", known)).toEqual(["GITHUB_WEBHOOK_SECRET"]);
    const typed: Draft = { choice: "github", secrets: ["MY_KEY"] };
    expect(secretsAfterSwitch(typed, "stripe", known)).toEqual(["MY_KEY"]);
    expect(secretsAfterSwitch(typed, "none", known)).toEqual([]);
  });
});

describe("the provider help", () => {
  test("every provider names its headers and where the secret comes from", () => {
    expect(PRESETS.length).toBe(10);
    for (const info of PRESETS) {
      const hint = presetHint(info);
      expect(hint).toContain(info.sends);
      expect(hint).toContain(info.label);
    }
  });
});
