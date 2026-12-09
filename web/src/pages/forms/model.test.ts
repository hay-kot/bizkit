import { describe, expect, test } from "bun:test";
import {
  absoluteEndpoint,
  exportPath,
  fillMs,
  fillSeconds,
  pickTab,
  previewText,
  validFillSeconds,
  validRedirect,
} from "./model";

describe("addresses", () => {
  test("a bare path gets the origin", () => {
    expect(absoluteEndpoint("/f/abc", "http://127.0.0.1:80")).toBe("http://127.0.0.1:80/f/abc");
    expect(absoluteEndpoint("https://hub.example/f/abc", "http://x")).toBe(
      "https://hub.example/f/abc",
    );
  });

  test("the export link names the form and the status", () => {
    expect(exportPath("w1", "p1", "f 1", "spam")).toBe(
      "/m/forms/workspaces/w1/projects/p1/forms/f%201/export.csv?status=spam",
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

describe("minimum fill time", () => {
  test("seconds and milliseconds convert both ways", () => {
    expect(fillSeconds(2000)).toBe("2");
    expect(fillSeconds(1500)).toBe("1.5");
    expect(fillMs("1.5")).toBe(1500);
    expect(fillMs(" 0 ")).toBe(0);
  });

  test("a time is 0 to 600 seconds", () => {
    for (const ok of ["0", "2", "0.5", "600"]) expect(validFillSeconds(ok)).toBe(true);
    for (const bad of ["", "-1", "601", "abc", "1.2345", "1e3"])
      expect(validFillSeconds(bad)).toBe(false);
  });
});
