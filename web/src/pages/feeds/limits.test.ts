import { describe, expect, test } from "bun:test";
import {
  MAX_RETENTION_DAYS,
  eventIdBody,
  eventIdOf,
  eventIdValid,
  inRange,
  limitBody,
  limitOf,
  limitValid,
  sameEventId,
  sameLimit,
  wholeNumber,
} from "./limits";

describe("limits", () => {
  test("null and undefined both mean keep all", () => {
    expect(limitOf(null)).toEqual({ keepAll: true, value: "" });
    expect(limitOf(undefined)).toEqual({ keepAll: true, value: "" });
    expect(limitOf(30)).toEqual({ keepAll: false, value: "30" });
  });

  test("only whole numbers count", () => {
    expect(wholeNumber(" 12 ")).toBe(12);
    for (const text of ["", "1.5", "-3", "1e3", "abc", "1234567890"]) {
      expect(wholeNumber(text)).toBeUndefined();
    }
  });

  test("a range check", () => {
    expect(inRange("1", MAX_RETENTION_DAYS)).toBe(true);
    expect(inRange("365", MAX_RETENTION_DAYS)).toBe(true);
    expect(inRange("0", MAX_RETENTION_DAYS)).toBe(false);
    expect(inRange("366", MAX_RETENTION_DAYS)).toBe(false);
  });

  test("keep all is valid with no number and sends null", () => {
    expect(limitValid({ keepAll: true, value: "" }, 365)).toBe(true);
    expect(limitValid({ keepAll: false, value: "" }, 365)).toBe(false);
    expect(limitBody({ keepAll: true, value: "9" })).toBe(null);
    expect(limitBody({ keepAll: false, value: "9" })).toBe(9);
  });

  test("compares limits by state and number", () => {
    expect(sameLimit(limitOf(null), { keepAll: true, value: "7" })).toBe(true);
    expect(sameLimit(limitOf(7), { keepAll: false, value: " 7" })).toBe(true);
    expect(sameLimit(limitOf(7), limitOf(null))).toBe(false);
    expect(sameLimit(limitOf(null), limitOf(7))).toBe(false);
  });
});

describe("the event id source", () => {
  test("reads the stored source", () => {
    expect(eventIdOf(null)).toEqual({ kind: "none", value: "" });
    expect(eventIdOf({ header: "X-Id" })).toEqual({ kind: "header", value: "X-Id" });
    expect(eventIdOf({ pointer: "/id" })).toEqual({ kind: "pointer", value: "/id" });
  });

  test("checks what the server checks", () => {
    expect(eventIdValid({ kind: "header", value: "X-GitHub-Delivery" })).toBe(true);
    expect(eventIdValid({ kind: "header", value: "not a header" })).toBe(false);
    expect(eventIdValid({ kind: "pointer", value: "/data/id" })).toBe(true);
    expect(eventIdValid({ kind: "pointer", value: "id" })).toBe(false);
    expect(eventIdValid({ kind: "none", value: "" })).toBe(true);
  });

  test("none sends nothing", () => {
    expect(eventIdBody({ kind: "none", value: "" })).toBe(null);
    expect(sameEventId({ kind: "none", value: "X-Old" }, { kind: "none", value: "" })).toBe(true);
    expect(
      sameEventId({ kind: "header", value: "X-Old" }, { kind: "header", value: "X-New" }),
    ).toBe(false);
    expect(eventIdBody({ kind: "pointer", value: " /id " })).toEqual({ pointer: "/id" });
  });
});
