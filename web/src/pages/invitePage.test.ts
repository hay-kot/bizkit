import { describe, expect, test } from "bun:test";
import { ApiFailure } from "../api";
import { inviteProblem } from "./invitePage";

describe("inviteProblem", () => {
  test("a missing invite says why it may be gone", () => {
    const words = inviteProblem(new ApiFailure(404, "Not found."));
    expect(words).toContain("used");
    expect(words).toContain("expired");
    expect(words).toContain("revoked");
  });

  test("a refused account and other failures are told plainly", () => {
    expect(inviteProblem(new ApiFailure(403, "Forbidden."))).toContain("can't join");
    expect(inviteProblem(new ApiFailure(429, "Too many tries. Try again later."))).toBe(
      "Too many tries. Try again later.",
    );
    expect(inviteProblem(new Error("boom"))).toContain("Try again");
  });
});
