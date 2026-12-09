import { describe, expect, test } from "bun:test";
import { ALTCHA_SCRIPT, embedSnippet } from "./snippet";

describe("embed snippet", () => {
  const html = embedSnippet("https://hub.example/f/abc123");

  test("posts to the endpoint with the three common fields when none are defined", () => {
    expect(html).toContain('<form method="post" action="https://hub.example/f/abc123">');
    for (const name of ["name", "email", "message"]) expect(html).toContain(`name="${name}"`);
    expect(html).not.toContain("altcha");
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
});

describe("embed snippet with fields", () => {
  const snippet = embedSnippet("/f/x", {
    fields: [
      { name: "email", kind: "email", required: true },
      { name: "site", kind: "url", label: "Your site" },
      { name: "age", kind: "number", max_length: 3 },
      { name: "message", kind: "text", required: true, max_length: 500 },
      { name: "subject", kind: "text", max_length: 80 },
      { name: "topic", kind: "choice", options: ["Sales", "A & B"], required: true },
      { name: "tags", kind: "choice", multiple: true, options: ["x", "y"] },
    ],
  });

  test("uses the input type and required attribute of each field", () => {
    expect(snippet).toContain('<input type="email" name="email" required>');
    expect(snippet).toContain('Your site <input type="url" name="site">');
    expect(snippet).toContain('<input type="number" name="age">');
  });

  test("a long text is a textarea with its length, a short one an input", () => {
    expect(snippet).toContain('<textarea name="message" required maxlength="500"></textarea>');
    expect(snippet).toContain('<input type="text" name="subject" maxlength="80">');
  });

  test("a choice is a select, several are checkboxes", () => {
    expect(snippet).toContain('<select name="topic" required>');
    expect(snippet).toContain('<option value="A &amp; B">A &amp; B</option>');
    expect(snippet.match(/type="checkbox" name="tags"/g)?.length).toBe(2);
  });

  test("does not offer the default fields, and keeps the honeypot", () => {
    expect(snippet).not.toContain('name="name"');
    expect(snippet).toContain('name="_gotcha"');
  });
});

describe("embed snippet in challenge mode", () => {
  const html = embedSnippet("https://hub.example/f/k", {
    challengeUrl: "https://hub.example/f/k/challenge",
  });

  test("adds the widget inside the form and the script after it", () => {
    expect(html).toContain(
      '<altcha-widget challengeurl="https://hub.example/f/k/challenge"></altcha-widget>',
    );
    expect(html.indexOf("<altcha-widget") < html.indexOf("</form>")).toBe(true);
    expect(html.indexOf(ALTCHA_SCRIPT) > html.indexOf("</form>")).toBe(true);
    expect(html).toContain('type="module"');
  });

  test("the script comes from the ALTCHA CDN", () => {
    expect(ALTCHA_SCRIPT.startsWith("https://cdn.jsdelivr.net/gh/altcha-org/altcha/")).toBe(true);
  });
});
