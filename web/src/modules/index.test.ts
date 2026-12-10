import { describe, expect, test } from "bun:test";
import { modules, navFor, paletteRows, resolve } from "./index";
import { sectionOf, shape } from "./match";
import { sectionsFor } from "./sections";

const routes = modules.flatMap((module) => module.routes);
const items = modules.flatMap((module) => module.nav);

describe("web modules", () => {
  test("every nav item links to a route of its own module and section", () => {
    for (const module of modules) {
      for (const item of module.nav) {
        const route = module.routes.find((r) => r.path === item.path);
        expect(route, `${module.name} nav item ${item.label}`).toBeDefined();
        expect(route?.section, `${item.label} section`).toBe(item.section);
      }
    }
  });

  test("a route's section matches its path", () => {
    for (const route of routes) expect(route.section, route.path).toBe(sectionOf(route.path));
  });

  test("no two routes answer the same paths", () => {
    const shapes = routes.map((route) => shape(route.path));
    expect(new Set(shapes).size, "route shapes").toBe(shapes.length);
  });

  test("module names are unique", () => {
    const names = modules.map((module) => module.name);
    expect(new Set(names).size).toBe(names.length);
  });

  test("nav orders are unique within a section", () => {
    for (const section of ["project", "workspace", "top"] as const) {
      const orders = navFor(section).map((item) => item.order);
      expect(new Set(orders).size, `${section} orders`).toBe(orders.length);
    }
  });

  test("a nav item's order sorts its section", () => {
    for (const section of ["project", "workspace"] as const) {
      const orders = navFor(section).map((item) => item.order);
      expect(orders).toEqual(orders.toSorted((a, b) => a - b));
    }
  });

  test("entity section keys are unique", () => {
    const keys = modules.flatMap((module) => (module.entitySections ?? []).map((s) => s.key));
    expect(new Set(keys).size).toBe(keys.length);
  });

  test("only core's top-level pages are public", () => {
    const open = routes.filter((route) => route.public).map((route) => route.path);
    expect(open.toSorted()).toEqual(["/invite/:token", "/sign-in", "/sign-in/email"]);
  });

  test("core adds create actions, and the token one only for admins", () => {
    const params = { ws: "acme", p: "site" };
    const admin = paletteRows({ ws: "acme", project: "site", admin: true }, params);
    const labels = admin.map((row) => row.label);
    expect(labels).toContain("New project");
    expect(labels).toContain("New token");
    expect(labels).toContain("New secret");
    const member = paletteRows({ ws: "acme", project: "site", admin: false }, params);
    expect(member.map((row) => row.label)).not.toContain("New token");
    const row = admin.find((r) => r.label === "New token");
    expect(row?.to).toBe("/w/acme/settings?tab=tokens&new=1");
  });

  test("resolve finds a page with its params", () => {
    expect(resolve("/")?.route.path).toBe("/");
    expect(resolve("/w/acme/projects")?.params).toEqual({ ws: "acme" });
    expect(resolve("/w/acme")?.route.path).toBe("/w/:ws");
    expect(resolve("/w/acme/p/site/secrets/")?.params).toEqual({ ws: "acme", p: "site" });
    expect(resolve("/invite/abc%20d")?.params).toEqual({ token: "abc d" });
    expect(resolve("/w/acme/nothing")).toBeUndefined();
    expect(resolve("/invite/%E0%A4%A")).toBeUndefined();
  });

  test("the palette lists the nav items the context can reach and hides admin rows from others", () => {
    const params = { ws: "acme", p: "site" };
    const all = paletteRows({ admin: true }, params).map((row) => row.label);
    expect(all).toContain("Secrets");
    expect(all).toContain("Settings");
    const member = paletteRows({ admin: false }, params).map((row) => row.label);
    expect(member).not.toContain("Settings");
    const nowhere = paletteRows({ admin: true }, {}).filter((row) => row.id.startsWith("nav:"));
    expect(nowhere, "nav rows need their params").toEqual([]);
    expect(items.length).toBeGreaterThan(0);
  });

  test("with the projects known, a project page gets one palette row per project", () => {
    const projects = [
      { id: "site", name: "Site" },
      { id: "app", name: "App" },
    ];
    const rows = paletteRows({ ws: "acme", admin: false, projects }, { ws: "acme" });
    const forms = rows.filter((row) => row.label.endsWith("> Forms"));
    expect(forms.map((row) => [row.label, row.to])).toEqual([
      ["Site > Forms", "/w/acme/p/site/forms"],
      ["App > Forms", "/w/acme/p/app/forms"],
    ]);
    expect(rows.map((row) => row.label)).not.toContain("Forms");
    expect(rows.map((row) => row.label)).toContain("Projects");
  });

  test("a module's links and palette rows go while its feature is off", () => {
    const params = { ws: "acme", p: "site" };
    const off = (name: string) => name !== "forms";
    const offLabels = navFor("project", modules, off).map((item) => item.label);
    expect(offLabels).toContain("Secrets");
    expect(offLabels).not.toContain("Forms");
    expect(navFor("project", modules, () => true).map((item) => item.label)).toContain("Forms");
    expect(offLabels).toContain("Feeds");
    const rows = (featureOn: (name: string) => boolean) =>
      paletteRows({ ws: "acme", project: "site", admin: true, featureOn }, params).map(
        (row) => row.label,
      );
    expect(rows(off)).not.toContain("Forms");
    expect(rows(off)).not.toContain("New form");
    expect(rows(() => true)).toContain("New form");
  });

  test("the feeds pages resolve with the feed id", () => {
    expect(resolve("/w/acme/p/site/feeds")?.module).toBe("feeds");
    expect(resolve("/w/acme/p/site/feeds/f1")?.params["id"]).toBe("f1");
  });

  test("the script editors resolve under their item, and there is no scripts list", () => {
    expect(resolve("/w/acme/p/site/scripts")).toBeUndefined();
    const editor = resolve("/w/acme/p/site/forms/f1/scripts/forms.pre_validate");
    expect(editor?.module).toBe("scripts");
    expect(editor?.params).toEqual({
      ws: "acme",
      p: "site",
      id: "f1",
      hook: "forms.pre_validate",
    });
    expect(resolve("/w/acme/p/site/feeds/f1/scripts/feeds.verify")?.module).toBe("scripts");
    const labels = navFor("project", modules, () => true).map((item) => item.label);
    expect(labels).not.toContain("Scripts");
  });

  test("the forms pages resolve with the form id", () => {
    expect(resolve("/w/acme/p/site/forms")?.module).toBe("forms");
    expect(resolve("/w/acme/p/site/forms/abc")?.params).toEqual({
      ws: "acme",
      p: "site",
      id: "abc",
    });
    const rows = paletteRows(
      { ws: "acme", project: "site", admin: true },
      { ws: "acme", p: "site" },
    );
    expect(rows.find((row) => row.label === "New form")?.to).toBe("/w/acme/p/site/forms?new=1");
  });

  test("scripts adds a tab to the form page and the feed page", () => {
    const sections = modules.flatMap((m) => m.entitySections ?? []);
    for (const kind of ["forms.form", "feeds.feed"]) {
      expect(sections.filter((s) => s.kind === kind).map((s) => s.label)).toContain("Scripts");
    }
  });

  test("feeds adds a Feed tab to the form page, which follows the feeds feature", () => {
    const labels = (featureOn: (name: string) => boolean) =>
      sectionsFor("forms.form", { featureOn, admin: true }).map((s) => s.label);
    expect(labels(() => true)).toEqual(["Scripts", "Feed"]);
    expect(labels((name) => name !== "feeds")).toEqual(["Scripts"]);
  });
});
