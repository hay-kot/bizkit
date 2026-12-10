import { expect, test } from "bun:test";
import { keepUnchanged } from "./keep";

test("keeps the old object for an unchanged item and takes the new one for a changed item", () => {
  const a = { id: "a", name: "A" };
  const b = { id: "b", name: "B" };
  const next = keepUnchanged(
    [a, b],
    [
      { id: "a", name: "A" },
      { id: "b", name: "Bee" },
      { id: "c", name: "C" },
    ],
  );
  expect(next[0]).toBe(a);
  expect(next[1]).toEqual({ id: "b", name: "Bee" });
  expect(next[1]).not.toBe(b);
  expect(next.map((item) => item.id)).toEqual(["a", "b", "c"]);
});

test("takes the new list as it is when there was none", () => {
  const next = [{ id: "a" }];
  expect(keepUnchanged(undefined, next)).toEqual(next);
});
