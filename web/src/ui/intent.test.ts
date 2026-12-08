import { describe, expect, test } from "bun:test";
import { withoutParam } from "./intentModel";

describe("withoutParam", () => {
  test("drops one param and keeps the rest", () => {
    expect(withoutParam("/w/a/projects", new URLSearchParams("new=1"), "new")).toBe(
      "/w/a/projects",
    );
    expect(withoutParam("/w/a/settings", new URLSearchParams("tab=tokens&new=1"), "new")).toBe(
      "/w/a/settings?tab=tokens",
    );
  });
});
