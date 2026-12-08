import { describe, expect, test } from "bun:test";
import { validMaxUses, validTokenName } from "./inputs";

describe("settings inputs", () => {
  test("an invite takes 1 to 50 uses", () => {
    expect(validMaxUses("1")).toBe(true);
    expect(validMaxUses("50")).toBe(true);
    expect(validMaxUses("0")).toBe(false);
    expect(validMaxUses("51")).toBe(false);
    expect(validMaxUses("2.5")).toBe(false);
    expect(validMaxUses("")).toBe(false);
  });

  test("a token name is 1 to 64 characters once trimmed", () => {
    expect(validTokenName("ci")).toBe(true);
    expect(validTokenName("   ")).toBe(false);
    expect(validTokenName("x".repeat(65))).toBe(false);
  });
});
