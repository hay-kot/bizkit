import { describe, expect, test } from "bun:test";
import type { FieldDef } from "../../api";
import {
  blankDraft,
  changed,
  moved,
  optionList,
  problemText,
  problemsByField,
  toDrafts,
  toFields,
} from "./fieldModel";

describe("drafts and fields", () => {
  test("a text field sends only what was set", () => {
    const draft = { ...blankDraft(), name: " email ", kind: "email" as const, required: true };
    expect(toFields([draft])).toEqual([{ name: "email", kind: "email", required: true }]);
  });

  test("a message keeps its length and label", () => {
    const draft = { ...blankDraft(), name: "message", label: "Your message", maxLength: "500" };
    expect(toFields([draft])).toEqual([
      { name: "message", kind: "text", label: "Your message", max_length: 500 },
    ]);
  });

  test("options and multiple belong to a choice only", () => {
    const base = {
      ...blankDraft(),
      name: "topic",
      options: "Sales\n\n Support \n",
      multiple: true,
    };
    expect(toFields([{ ...base, kind: "choice" }])).toEqual([
      { name: "topic", kind: "choice", options: ["Sales", "Support"], multiple: true },
    ]);
    expect(toFields([{ ...base, kind: "text" }])).toEqual([{ name: "topic", kind: "text" }]);
  });

  test("saved fields come back as drafts and round-trip", () => {
    const saved: FieldDef[] = [
      { name: "email", kind: "email", required: true },
      { name: "topic", kind: "choice", options: ["a", "b"], multiple: true, max_length: 20 },
    ];
    expect(toFields(toDrafts(saved))).toEqual(saved);
  });

  test("an unchanged builder is not dirty, an edit is", () => {
    const saved: FieldDef[] = [{ name: "email", kind: "email" }];
    expect(changed(toDrafts(saved), saved)).toBe(false);
    const edited = toDrafts(saved).map((d) => ({ ...d, required: true }));
    expect(changed(edited, saved)).toBe(true);
  });

  test("options split by line", () => {
    expect(optionList("a\n b \n\n")).toEqual(["a", "b"]);
  });
});

describe("reordering", () => {
  test("moves an item up or down", () => {
    expect(moved(["a", "b", "c"], 1, -1)).toEqual(["b", "a", "c"]);
    expect(moved(["a", "b", "c"], 1, 1)).toEqual(["a", "c", "b"]);
  });

  test("stays put at either end", () => {
    expect(moved(["a", "b"], 0, -1)).toEqual(["a", "b"]);
    expect(moved(["a", "b"], 1, 1)).toEqual(["a", "b"]);
  });
});

describe("server errors", () => {
  test("a path names the field by position", () => {
    const found = problemsByField({
      "fields[0].name": ["must not start with _"],
      "fields[2]": ["is not valid"],
      "fields[2].options": ["need at least one"],
      min_fill_ms: ["must be at most 600000"],
    });
    expect([...found.keys()]).toEqual([0, 2]);
    expect(found.get(0)?.map(problemText)).toEqual(["name must not start with _"]);
    expect(found.get(2)?.map(problemText)).toEqual(["is not valid", "options need at least one"]);
  });

  test("no errors give no problems", () => {
    expect(problemsByField(undefined).size).toBe(0);
  });
});
