import { describe, expect, test } from "bun:test";
import { absoluteEndpoint, embedSnippet, pickTab, previewText, validRedirect } from "./model";

describe("embed snippet", () => {
  const html = embedSnippet("https://hub.example/f/abc123");

  test("posts to the endpoint with the three fields", () => {
    expect(html).toContain('<form method="post" action="https://hub.example/f/abc123">');
    for (const name of ["name", "email", "message"]) expect(html).toContain(`name="${name}"`);
  });

  test("carries a honeypot that sits off-screen and is skipped by keyboards and readers", () => {
    const line = html.split("\n").filter((l) => l.includes("_gotcha") || l.includes("-9999px"));
    expect(line.join(" ")).toContain('tabindex="-1"');
    expect(line.join(" ")).toContain('aria-hidden="true"');
    expect(line.join(" ")).toContain("left: -9999px");
  });

  test("escapes quotes in the address", () => {
    expect(embedSnippet('/f/a"b')).toContain('action="/f/a&quot;b"');
  });

  test("a bare path gets the origin", () => {
    expect(absoluteEndpoint("/f/abc", "http://127.0.0.1:80")).toBe("http://127.0.0.1:80/f/abc");
    expect(absoluteEndpoint("https://hub.example/f/abc", "http://x")).toBe(
      "https://hub.example/f/abc",
    );
  });
});

describe("submission text", () => {
  test("a preview joins the values and cuts long ones", () => {
    expect(previewText({ a: "one", b: ["x", "y"], c: "" })).toBe("one / x, y");
    expect(previewText({ a: "x".repeat(100) }, 10)).toBe("xxxxxxxxx...");
  });
});

describe("tabs and redirect", () => {
  test("an unknown tab falls back to the first", () => {
    expect(pickTab("embed", ["submissions", "embed"])).toBe("embed");
    expect(pickTab("nope", ["submissions", "embed"])).toBe("submissions");
    expect(pickTab(null, ["submissions"])).toBe("submissions");
  });

  test("a redirect is empty or an absolute http(s) URL", () => {
    expect(validRedirect("")).toBe(true);
    expect(validRedirect("https://example.com/thanks")).toBe(true);
    expect(validRedirect("/thanks")).toBe(false);
    expect(validRedirect("javascript:alert(1)")).toBe(false);
  });
});
