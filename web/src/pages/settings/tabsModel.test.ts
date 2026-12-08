import { describe, expect, test } from "bun:test";
import { settingsTab } from "./tabsModel";

describe("settingsTab", () => {
  test("names a known tab and falls back to General", () => {
    expect(settingsTab("tokens")).toBe("tokens");
    expect(settingsTab("features")).toBe("features");
    expect(settingsTab("nope")).toBe("general");
    expect(settingsTab(null)).toBe("general");
  });
});
