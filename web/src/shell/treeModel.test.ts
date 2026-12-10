import { describe, expect, test } from "bun:test";
import { isOpen, parseTree, withGroup } from "./treeModel";

describe("the sidebar's project groups", () => {
  test("a group with no entry is open only while its project is the current one", () => {
    expect(isOpen({}, "acme", "site", "site")).toBe(true);
    expect(isOpen({}, "acme", "app", "site")).toBe(false);
    expect(isOpen({}, "acme", "app", undefined)).toBe(false);
  });

  test("a stored choice wins, per workspace", () => {
    const state = withGroup(withGroup({}, "acme", "site", false), "acme", "app", true);
    expect(isOpen(state, "acme", "site", "site")).toBe(false);
    expect(isOpen(state, "acme", "app", "site")).toBe(true);
    expect(isOpen(state, "other", "site", "site")).toBe(true);
  });

  test("setting a group to what it already is keeps the same object", () => {
    const state = withGroup({}, "acme", "site", true);
    expect(withGroup(state, "acme", "site", true)).toBe(state);
  });

  test("reads back what it wrote and drops anything else", () => {
    const state = withGroup({}, "acme", "site", true);
    expect(parseTree(JSON.stringify(state))).toEqual(state);
    expect(parseTree("not json")).toEqual({});
    expect(parseTree(null)).toEqual({});
    expect(parseTree('{"acme":{"site":"yes","app":false},"x":3}')).toEqual({
      acme: { app: false },
    });
  });
});
