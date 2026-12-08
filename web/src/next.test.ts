import { describe, expect, test } from "bun:test";
import { googleStartHref, safeNext, signInHref } from "./next";

describe("sign-in return path", () => {
  test("safeNext keeps a path of this app and turns anything else into the home page", () => {
    expect(safeNext("/w/acme/projects?x=1")).toBe("/w/acme/projects?x=1");
    expect(safeNext("//evil.example")).toBe("/");
    expect(safeNext("/\\evil.example")).toBe("/");
    expect(safeNext("https://evil.example")).toBe("/");
    expect(safeNext("javascript:alert(1)")).toBe("/");
    expect(safeNext("")).toBe("/");
    expect(safeNext(null)).toBe("/");
  });

  test("signInHref carries the page the person asked for", () => {
    expect(signInHref("/w/a/settings", "?tab=x")).toBe(
      "/sign-in?next=%2Fw%2Fa%2Fsettings%3Ftab%3Dx",
    );
    expect(signInHref("/")).toBe("/sign-in");
    expect(signInHref("/sign-in")).toBe("/sign-in");
  });

  test("googleStartHref leaves out a next that is the home page", () => {
    expect(googleStartHref("/")).toBe("/auth/google/start");
    expect(googleStartHref("/w/a")).toBe("/auth/google/start?next=%2Fw%2Fa");
  });
});
