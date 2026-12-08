import { describe, expect, test } from "bun:test";
import { describeAgent, formatAgo, formatDate, formatExpiry, formatUses } from "./format";

describe("formatters", () => {
  test("formatDate writes a short date and tolerates nothing", () => {
    expect(formatDate("2026-12-08T10:00:00Z", "UTC")).toBe("Dec 8, 2026");
    expect(formatDate(undefined)).toBe("");
    expect(formatDate("not a date")).toBe("");
  });

  test("formatExpiry says Never without a time", () => {
    expect(formatExpiry(null)).toBe("Never");
    expect(formatExpiry("2027-01-01T00:00:00Z", "UTC")).toBe("Jan 1, 2027");
  });

  test("formatUses", () => {
    expect(formatUses(1, 3)).toBe("1 of 3 used");
  });

  test("formatAgo uses the largest whole unit", () => {
    const now = Date.parse("2026-12-08T12:00:00Z");
    expect(formatAgo("2026-12-08T11:59:30Z", now)).toBe("just now");
    expect(formatAgo("2026-12-08T11:59:00Z", now)).toBe("1 minute ago");
    expect(formatAgo("2026-12-08T09:00:00Z", now)).toBe("3 hours ago");
    expect(formatAgo("2026-12-05T12:00:00Z", now)).toBe("3 days ago");
    expect(formatAgo(null, now)).toBe("Never");
  });

  test("describeAgent names the browser and system", () => {
    expect(
      describeAgent(
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 Chrome/120.0 Safari/537.36",
      ),
    ).toBe("Chrome on macOS");
    expect(describeAgent("curl/8")).toBe("Unknown device");
    expect(describeAgent(null)).toBe("Unknown device");
  });
});
