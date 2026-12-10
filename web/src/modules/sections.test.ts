import { describe, expect, test } from "bun:test";
import { sectionsFor } from "./sections";
import { defineWebModule } from "./types";

const load = () => Promise.reject(new Error("not loaded in this test"));
const owner = defineWebModule({
  name: "owner",
  routes: [],
  nav: [],
});
const adds = defineWebModule({
  name: "adds",
  feature: "adds",
  routes: [],
  nav: [],
  entitySections: [
    { key: "adds.notes", label: "Notes", icon: "scripts", kind: "owner.thing", component: load },
    {
      key: "adds.secret",
      label: "Secret",
      icon: "secrets",
      kind: "owner.thing",
      component: load,
      adminOnly: true,
    },
    { key: "adds.other", label: "Other", icon: "feed", kind: "owner.other", component: load },
  ],
});

describe("entity sections", () => {
  test("a page gets the sections of its kind", () => {
    const got = sectionsFor("owner.thing", { featureOn: () => true, admin: true }, [owner, adds]);
    expect(got.map((s) => s.key)).toEqual(["adds.notes", "adds.secret"]);
  });

  test("a module that is off adds nothing, and admin-only waits for an admin", () => {
    expect(sectionsFor("owner.thing", { featureOn: () => false, admin: true }, [adds])).toEqual([]);
    const member = sectionsFor("owner.thing", { featureOn: () => true, admin: false }, [adds]);
    expect(member.map((s) => s.key)).toEqual(["adds.notes"]);
  });
});
