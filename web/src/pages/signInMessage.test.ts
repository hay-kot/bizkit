import { describe, expect, test } from "bun:test";
import { signInMessage } from "./signInMessage";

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
