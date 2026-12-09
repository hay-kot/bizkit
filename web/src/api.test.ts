import { describe, expect, test } from "bun:test";
import { call, failureMessage, fillPath, queryString, sentence } from "./api";

describe("api helpers", () => {
  test("fillPath escapes each param and refuses a missing one", () => {
    expect(fillPath("/api/v1/workspaces/{workspace_id}/projects", { workspace_id: "a b/c" })).toBe(
      "/api/v1/workspaces/a%20b%2Fc/projects",
    );
    expect(fillPath("/api/v1/me")).toBe("/api/v1/me");
    expect(() => fillPath("/x/{id}", {})).toThrow("missing path parameter id");
  });

  test("sentence capitalizes and ends with a full stop", () => {
    expect(sentence("that slug is taken")).toBe("That slug is taken.");
    expect(sentence("Done!")).toBe("Done!");
  });

  test("failureMessage prefers the field problems", () => {
    expect(
      failureMessage({
        message: "invalid input",
        fields: { name: ["must be 1 to 120 characters"] },
      }),
    ).toBe("Name must be 1 to 120 characters.");
    expect(failureMessage({ message: "forbidden" })).toBe("Forbidden.");
  });
});

describe("queryString", () => {
  test("keeps the params that have a value and escapes them", () => {
    expect(queryString({ kind: "forms.form", limit: 5 })).toBe("?kind=forms.form&limit=5");
    expect(queryString({ kind: "a b", limit: undefined, skip: null })).toBe("?kind=a+b");
    expect(queryString()).toBe("");
  });

  test("call passes its signal to fetch, so an aborted call rejects", async () => {
    const real = globalThis.fetch;
    let seen: AbortSignal | null | undefined;
    globalThis.fetch = ((_url: string, init?: RequestInit) => {
      seen = init?.signal;
      return Promise.reject(new DOMException("aborted", "AbortError"));
    }) as typeof fetch;
    try {
      const held = new AbortController();
      held.abort();
      const failed = await call("get", "/api/v1/me", { signal: held.signal }).then(
        () => undefined,
        (failure: unknown) => failure,
      );
      expect(failed instanceof DOMException).toBe(true);
      expect(seen).toBe(held.signal);
    } finally {
      globalThis.fetch = real;
    }
  });
});
