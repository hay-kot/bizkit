import { describe, expect, test } from "bun:test";
import {
  bodyText,
  consumeLoop,
  headersText,
  mcpArguments,
  mcpConfig,
  parseHeaderLines,
  receivedAt,
  verifierLabel,
  verifierSecrets,
  verifierSummary,
  verifyAnswer,
} from "./model";
import type { Verifier } from "./api";

const github: Verifier = {
  kind: "hmac_body",
  algorithm: "sha256",
  encoding: "hex",
  header: "X-Hub-Signature-256",
  prefix: "sha256=",
  preset: "github",
  secrets: ["GITHUB_WEBHOOK_SECRET", "OLD_SECRET"],
};

describe("verifier words", () => {
  test("labels", () => {
    expect(verifierLabel({ kind: "none" })).toBe("None");
    expect(verifierLabel(github)).toBe("GitHub");
    expect(verifierLabel({ ...github, preset: null })).toBe("HMAC");
  });
  test("secret names", () => {
    expect(verifierSecrets({ kind: "none" })).toEqual([]);
    expect(verifierSecrets(github)).toEqual(["GITHUB_WEBHOOK_SECRET", "OLD_SECRET"]);
  });
  test("summary", () => {
    expect(verifierSummary({ kind: "none" })).toContain("not verified");
    expect(verifierSummary(github)).toContain("X-Hub-Signature-256");
    expect(verifierSummary(github)).toContain("GITHUB_WEBHOOK_SECRET, OLD_SECRET");
  });
});

describe("bodyText", () => {
  test("pretty-prints JSON", () => {
    expect(bodyText({ body: '{"a":1,"b":[2]}', body_encoding: "utf8" })).toBe(
      '{\n  "a": 1,\n  "b": [\n    2\n  ]\n}',
    );
  });
  test("keeps other text as sent", () => {
    expect(bodyText({ body: "a=1&b=2", body_encoding: "utf8" })).toBe("a=1&b=2");
  });
  test("notes an empty and a binary body", () => {
    expect(bodyText({ body: "", body_encoding: "utf8" })).toBe("Empty body.");
    expect(bodyText({ body: "AAEC", body_encoding: "base64" })).toContain("AAEC");
    expect(bodyText({ body: "AAEC", body_encoding: "base64" })).toContain("Binary");
  });
});

test("headers sort by name", () => {
  expect(headersText({ "x-b": "2", "content-type": "text/plain" })).toBe(
    "content-type: text/plain\nx-b: 2",
  );
});

test("the consume loop follows next_cursor and holds each read", () => {
  const loop = consumeLoop("https://bk.example", "f1");
  expect(loop).toContain('url="https://bk.example/api/v1/feeds/f1/events"');
  expect(loop).toContain('"$url?after=$after&wait=25"');
  expect(loop).toContain("after=$(printf '%s' \"$page\" | jq -r '.next_cursor')");
  expect(loop.split("\n")[1]).toBe("after=0");
});

test("the MCP snippets", () => {
  const config = JSON.parse(mcpConfig("https://bk.example")) as {
    mcpServers: { bizkit: { url: string; headers: { Authorization: string } } };
  };
  expect(config.mcpServers.bizkit.url).toBe("https://bk.example/mcp");
  expect(config.mcpServers.bizkit.headers.Authorization).toBe("Bearer <token>");
  expect(JSON.parse(mcpArguments("p1", "f1"))).toEqual({
    project_id: "p1",
    feed_id: "f1",
    after: 0,
    wait: 10,
  });
});

test("received time", () => {
  expect(receivedAt("2026-12-08T14:03:21Z", "UTC")).toContain("14:03:21");
  expect(receivedAt("nope")).toBe("");
});

describe("the test-verify box", () => {
  test("reads header lines", () => {
    expect(parseHeaderLines("Stripe-Signature: t=1,v1=ab\n\n  X-Other :  a: b ")).toEqual({
      headers: [
        ["Stripe-Signature", "t=1,v1=ab"],
        ["X-Other", "a: b"],
      ],
    });
    expect(parseHeaderLines("")).toEqual({ headers: [] });
    expect(parseHeaderLines("ok: 1\nnot a header")).toEqual({
      problem: 'Line 2 is not "Name: value".',
    });
    expect(parseHeaderLines(": value")).toEqual({ problem: 'Line 1 is not "Name: value".' });
  });

  test("words the answer", () => {
    expect(verifyAnswer({ ok: true, verified_by: "hmac_body:A" })).toBe(
      "Accepted, verified by hmac_body:A.",
    );
    expect(verifyAnswer({ ok: false, reason: "no matching signature" })).toBe(
      "Refused: no matching signature",
    );
  });
});
