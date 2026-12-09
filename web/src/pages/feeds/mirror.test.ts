import { describe, expect, test } from "bun:test";
import type { Feed } from "./api";
import { NEW_FEED, mirrorChoices, mirrorFeedName, sourceHref } from "./mirror";

const feed = (id: string, name: string) => ({ id, name }) as Feed;

describe("the feed made for a form", () => {
  test("is named after the form", () => {
    expect(mirrorFeedName("  Contact ")).toBe("Contact submissions");
  });

  test("fits the name limit", () => {
    expect(mirrorFeedName("x".repeat(300)).length).toBe(120);
  });
});

describe("mirror choices", () => {
  test("skip the feeds that already mirror the form and end with Create", () => {
    const choices = mirrorChoices([feed("a", "Alpha"), feed("b", "Beta")], ["a"]);
    expect(choices).toEqual([
      { value: "b", label: "Beta" },
      { value: NEW_FEED, label: "Create a feed for this form" },
    ]);
  });
});

describe("source links", () => {
  test("a form links to its page and an unknown kind to nothing", () => {
    expect(sourceHref("forms.form", "f 1", { ws: "acme", p: "site" })).toBe(
      "/w/acme/p/site/forms/f%201",
    );
    expect(sourceHref("other.thing", "1", { ws: "acme", p: "site" })).toBeUndefined();
  });
});
