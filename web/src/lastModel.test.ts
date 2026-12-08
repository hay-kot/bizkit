import { describe, expect, test } from "bun:test";
import { EMPTY_LAST, parseLast, projectToOpen, remembered } from "./lastModel";

describe("last opened", () => {
  test("parseLast keeps strings and drops anything else", () => {
    expect(parseLast(null)).toEqual(EMPTY_LAST);
    expect(parseLast("not json")).toEqual(EMPTY_LAST);
    expect(parseLast("[1]")).toEqual({ projects: {} });
    expect(parseLast('{"ws":"a","projects":{"a":"p","b":3}}')).toEqual({
      ws: "a",
      projects: { a: "p" },
    });
  });

  test("remembered records the project per workspace", () => {
    const one = remembered(EMPTY_LAST, "a", "p1");
    const two = remembered(one, "b", "p2");
    expect(two).toEqual({ ws: "b", projects: { a: "p1", b: "p2" } });
  });

  test("a page naming only a workspace keeps that workspace's project", () => {
    const before = { ws: "a", projects: { a: "p1", b: "p2" } };
    expect(remembered(before, "b", undefined)).toEqual({ ws: "b", projects: before.projects });
    expect(remembered(before, "a", undefined)).toBe(before);
  });

  test("projectToOpen prefers the last project that still exists", () => {
    const known = [{ id: "p1" }, { id: "p2" }];
    expect(projectToOpen({ projects: { a: "p2" } }, "a", known)).toBe("p2");
    expect(projectToOpen({ projects: { a: "gone" } }, "a", known)).toBe("p1");
    expect(projectToOpen(EMPTY_LAST, "a", [])).toBeUndefined();
  });
});
