import { describe, expect, test } from "bun:test";
import {
  codeComplete,
  emailFieldMessage,
  formatCode,
  problemFor,
  startMessage,
  verifyMessage,
} from "./emailSignIn";

describe("formatCode", () => {
  test("shows XXXX-XXXX while typing", () => {
    expect(formatCode("")).toBe("");
    expect(formatCode("ab1")).toBe("AB1");
    expect(formatCode("abcd")).toBe("ABCD");
    expect(formatCode("abcde")).toBe("ABCD-E");
  });

  test("drops spaces and dashes, and stops at 8 characters", () => {
    expect(formatCode(" abcd - efgh ")).toBe("ABCD-EFGH");
    expect(formatCode("abcdefghjk")).toBe("ABCD-EFGH");
  });

  test("codeComplete needs 8 characters", () => {
    expect(codeComplete("ABCD-EFG")).toBe(false);
    expect(codeComplete("ABCD-EFGH")).toBe(true);
    expect(codeComplete("abcd efgh")).toBe(true);
  });
});

describe("problems", () => {
  test("a status maps to a problem", () => {
    expect(problemFor(422)).toBe("invalid");
    expect(problemFor(401)).toBe("expired");
    expect(problemFor(429)).toBe("limited");
    expect(problemFor(404)).toBe("unavailable");
    expect(problemFor(500)).toBe("failed");
  });

  test("a wrong code and a bad link read differently", () => {
    expect(verifyMessage("expired", "code")).toBe(
      "That code is wrong or expired. Ask for a new key.",
    );
    expect(verifyMessage("expired", "link")).toContain("opened in another browser");
    expect(verifyMessage("limited", "code")).toContain("Too many tries");
  });

  test("the email field shows the server's complaint or a plain one", () => {
    expect(emailFieldMessage({ error: { fields: { email: ["is not an email address"] } } })).toBe(
      "Email is not an email address.",
    );
    expect(emailFieldMessage(undefined)).toContain("Enter an email address");
    expect(startMessage("invalid", {})).toContain("Enter an email address");
    expect(startMessage("limited")).toContain("Too many tries");
  });
});
