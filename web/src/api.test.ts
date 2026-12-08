import { describe, expect, test } from "bun:test";
import { failureMessage, fillPath, sentence } from "./api";

describe("api helpers", () => {
  test("fillPath escapes each param and refuses a missing one", () => {
    expect(fillPath("/api/v1/workspaces/{workspace_id}/projects", { workspace_id: "a b/c" })).toBe(
      "/api/v1/workspaces/a%20b%2Fc/projects",
    );
    expect(fillPath("/api/v1/me")).toBe("/api/v1/me");
    expect(() => fillPath("/x/{id}", {})).toThrow("missing path parameter id");
  });

  test("sentence capitalizes and ends with a full stop", () => {
    expect(sentence("that slug is taken")).toBe("That slug is taken.");
    expect(sentence("Done!")).toBe("Done!");
  });

  test("failureMessage prefers the field problems", () => {
    expect(
      failureMessage({
        message: "invalid input",
        fields: { name: ["must be 1 to 120 characters"] },
      }),
    ).toBe("Name must be 1 to 120 characters.");
    expect(failureMessage({ message: "forbidden" })).toBe("Forbidden.");
  });
});
