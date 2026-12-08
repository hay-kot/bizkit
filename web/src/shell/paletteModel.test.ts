import { describe, expect, test } from "bun:test";
import type { PaletteRow } from "../modules/types";
import { filterRows, moveActive } from "./paletteModel";

const row = (id: string, label: string, extra: Partial<PaletteRow> = {}): PaletteRow => ({
  id,
  label,
  group: "Go to",
  to: `/${id}`,
  ...extra,
});

const rows = [
  row("a", "Projects"),
  row("b", "New form", { group: "Forms", kind: "action", keywords: ["create", "add"] }),
  row("c", "Contact form", { group: "Forms", kind: "form" }),
  row("d", "Secrets"),
];

describe("palette filter", () => {
  test("no query lists every row in order", () => {
    expect(filterRows(rows, "  ").map((r) => r.id)).toEqual(["a", "b", "c", "d"]);
  });

  test("every word must match somewhere in the row", () => {
    expect(filterRows(rows, "form").map((r) => r.id)).toEqual(["b", "c"]);
    expect(filterRows(rows, "forms create").map((r) => r.id)).toEqual(["b"]);
    expect(filterRows(rows, "zzz")).toEqual([]);
  });

  test("a label that starts with the word comes first", () => {
    expect(filterRows(rows, "form").map((r) => r.id)).toEqual(["b", "c"]);
    expect(filterRows(rows, "contact").map((r) => r.id)).toEqual(["c"]);
    const mixed = [row("x", "Reform"), row("y", "Form")];
    expect(filterRows(mixed, "form").map((r) => r.id)).toEqual(["y", "x"]);
  });

  test("keywords and kind find a row but are not its label", () => {
    expect(filterRows(rows, "add").map((r) => r.id)).toEqual(["b"]);
    expect(filterRows(rows, "action").map((r) => r.id)).toEqual(["b"]);
  });

  test("the active row wraps at both ends", () => {
    expect(moveActive(-1, 1, 3)).toBe(0);
    expect(moveActive(-1, -1, 3)).toBe(2);
    expect(moveActive(2, 1, 3)).toBe(0);
    expect(moveActive(0, -1, 3)).toBe(2);
    expect(moveActive(0, 1, 0)).toBe(-1);
  });
});
