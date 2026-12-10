import { describe, expect, test } from "bun:test";
import { signInLede, signInMessage } from "./signInMessage";

describe("sign-in errors", () => {
  test("no error says nothing", () => {
    expect(signInMessage(null)).toBeUndefined();
    expect(signInMessage("")).toBeUndefined();
  });

  test("each code the server sends has its own words", () => {
    const texts = ["not_allowed", "expired", "failed", "unavailable"].map((c) => signInMessage(c));
    expect(new Set(texts).size).toBe(4);
    for (const text of texts) expect(text).toBeTruthy();
  });

  test("an unknown code reads as a failure", () => {
    expect(signInMessage("whatever")).toBe(signInMessage("failed"));
  });
});

describe("sign-in lede", () => {
  test("it names the methods on offer", () => {
    expect(signInLede({ google: true, email: false })).toContain("Google");
    expect(signInLede({ google: false, email: true })).not.toContain("Google");
    const both = signInLede({ google: true, email: true });
    expect(both).toContain("Google");
    expect(both).toContain("email");
  });
});
