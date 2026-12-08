import { describe, expect, test } from "bun:test";
import { fill, match, sectionOf, shape } from "./match";

describe("path patterns", () => {
  test("match returns params and ignores a trailing slash", () => {
    expect(match("/w/:ws/p/:p/forms/:id", "/w/a/p/b/forms/7")).toEqual({
      ws: "a",
      p: "b",
      id: "7",
    });
    expect(match("/w/:ws/projects", "/w/a/projects/")).toEqual({ ws: "a" });
    expect(match("/", "/")).toEqual({});
  });

  test("match refuses a different length, a different word and a bad escape", () => {
    expect(match("/w/:ws/projects", "/w/a")).toBeUndefined();
    expect(match("/w/:ws/projects", "/w/a/settings")).toBeUndefined();
    expect(match("/w/:ws/projects", "/w/a/projects/more")).toBeUndefined();
    expect(match("/invite/:token", "/invite/%E0%A4%A")).toBeUndefined();
  });

  test("a param holds one decoded segment, slashes included when escaped", () => {
    expect(match("/w/:ws", "/w/a%2Fb")).toEqual({ ws: "a/b" });
  });

  test("fill builds the path, escaping params, or says a param is missing", () => {
    expect(fill("/w/:ws/p/:p/secrets", { ws: "a b", p: "c" })).toBe("/w/a%20b/p/c/secrets");
    expect(fill("/w/:ws/p/:p/secrets", { ws: "a" })).toBeUndefined();
    expect(fill("/", {})).toBe("/");
  });

  test("shape erases param names", () => {
    expect(shape("/w/:ws/p/:p/forms/:id")).toBe("/w/:/p/:/forms/:");
    expect(shape("/w/:a/projects")).toBe(shape("/w/:b/projects"));
  });

  test("sectionOf reads the prefix", () => {
    expect(sectionOf("/")).toBe("top");
    expect(sectionOf("/invite/:token")).toBe("top");
    expect(sectionOf("/w/:ws/settings")).toBe("workspace");
    expect(sectionOf("/w/:ws/p/:p/forms")).toBe("project");
    expect(sectionOf("/w/acme/settings")).toBe("top");
  });
});
