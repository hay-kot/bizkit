import { describe, expect, test } from "bun:test";
import { validSecretName, validSecretValue } from "./secretName";

describe("secret rules", () => {
  test("names start with a letter and use A-Z, 0-9 and _", () => {
    expect(validSecretName("STRIPE_KEY")).toBe(true);
    expect(validSecretName("a1")).toBe(true);
    expect(validSecretName("1ABC")).toBe(false);
    expect(validSecretName("has-dash")).toBe(false);
    expect(validSecretName("")).toBe(false);
    expect(validSecretName("A".repeat(64))).toBe(true);
    expect(validSecretName("A".repeat(65))).toBe(false);
  });

  test("values are 1 byte to 4 KiB, counted in bytes", () => {
    expect(validSecretValue("")).toBe(false);
    expect(validSecretValue("x")).toBe(true);
    expect(validSecretValue("x".repeat(4096))).toBe(true);
    expect(validSecretValue("x".repeat(4097))).toBe(false);
    expect(validSecretValue("é".repeat(2049))).toBe(false);
  });
});
