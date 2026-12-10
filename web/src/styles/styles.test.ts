import { expect, test } from "bun:test";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

// Hayden, 2026-12-10: no card or row draws a coloured left edge, the bar that bends round a rounded corner.
// State shows as a dot, a chip, or a uniform full border. A 1 px left border stays allowed: it divides two
// parts (the copy button, a side panel), it is not an accent.

type Rule = { selector: string; body: string };

function rulesOf(css: string): Rule[] {
  const flat = css.replace(/\/\*[\s\S]*?\*\//g, "");
  return [...flat.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((match) => ({
    selector: (match[1] ?? "").trim(),
    body: match[2] ?? "",
  }));
}

/** Why a rule draws a left-edge accent, or undefined when it does not. */
function leftAccent(rule: Rule): string | undefined {
  const wide = /border-(left|inline-start)(-width)?\s*:\s*(?:[^;]*\s)?([2-9]|\d{2,})px/.exec(
    rule.body,
  );
  if (wide) return wide[0];
  const colour = /border-(left|inline-start)-color\s*:/.exec(rule.body);
  // CodeMirror draws its caret as a left border.
  if (colour && !rule.selector.includes(".cm-cursor")) return colour[0];
  const inset = /box-shadow\s*:[^;]*inset\s+(-?\d+(?:\.\d+)?)px/.exec(rule.body);
  if (inset && Number(inset[1]) !== 0) return inset[0];
  return undefined;
}

const dir = decodeURIComponent(new URL(".", import.meta.url).pathname);
const sheets = readdirSync(dir, { withFileTypes: true })
  .filter((entry) => !entry.isDirectory() && entry.name.endsWith(".css"))
  .map((entry) => entry.name);

test("finds the stylesheets", () => {
  expect(sheets).toContain("ui.css");
});

test("no rule draws a left-edge accent", () => {
  const found = sheets.flatMap((name) =>
    rulesOf(readFileSync(join(dir, name), "utf8")).flatMap((rule) => {
      const why = leftAccent(rule);
      return why ? [`${name}: ${rule.selector} (${why})`] : [];
    }),
  );
  expect(found).toEqual([]);
});

test("catches the accent forms it guards against", () => {
  const accent = (body: string, selector = ".card") => leftAccent({ selector, body });
  expect(accent("border-left: 3px solid var(--accent);")).toBeDefined();
  expect(accent("border-left-width: 2px;")).toBeDefined();
  expect(accent("border-left-color: var(--ok);")).toBeDefined();
  expect(accent("box-shadow: inset 3px 0 0 var(--accent);")).toBeDefined();
  expect(accent("border-left: 1px solid var(--line);")).toBeUndefined();
  expect(accent("box-shadow: inset 0 -2px 0 var(--accent);")).toBeUndefined();
  expect(accent("border-left-color: var(--text);", ".cm-editor .cm-cursor")).toBeUndefined();
});
