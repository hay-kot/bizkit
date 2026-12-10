import type { Component } from "solid-js";
import type { Section } from "./match";

export type { Section };

/**
 * A page, loaded on first use. The loader keeps the registry free of component code, so tests and the
 * palette can read it without a DOM, and each page ships as its own chunk.
 */
export type PageLoader = () => Promise<{ default: Component }>;

export type WebRoute = {
  /** The full pattern, such as `/w/:ws/p/:p/forms/:id`. Its prefix decides the section. */
  path: string;
  section: Section;
  component: PageLoader;
  /** Reachable while signed out: the sign-in page and an invite link. */
  public?: boolean;
};

/**
 * The icon a registry entry asks for, by name. The registry holds no component code, so the shell maps the
 * name to a Lucide icon (`ui/icons.ts`, `moduleIcons`).
 */
export type ModuleIcon =
  | "projects"
  | "settings"
  | "secrets"
  | "forms"
  | "feeds"
  | "scripts"
  | "feed";

/** A link in the sidebar. `path` names one of the module's routes and has no params but the section's own. */
export type NavItem = {
  label: string;
  icon: ModuleIcon;
  path: string;
  section: Section;
  /** Lower comes first within its section. Core uses 0-99; feature modules start at 100. */
  order: number;
  /** Only workspace admins see it. */
  adminOnly?: boolean;
};

/** What a palette source knows about where the person is. */
export type PaletteContext = {
  ws?: string;
  project?: string;
  admin: boolean;
  /** Whether a module is on in the workspace. Left out, every module counts as on. */
  featureOn?: (name: string) => boolean;
  /** The workspace's projects. Given, project pages get a row per project. */
  projects?: readonly { id: string; name: string }[];
};

/**
 * A row in the command palette. `group` is the container (`Forms`), `kind` a muted type word (`form`),
 * and `keywords` hold the verbs that find it. `to` is where picking it goes.
 */
export type PaletteRow = {
  id: string;
  label: string;
  group: string;
  kind?: string;
  keywords?: string[];
  to: string;
};

export type PaletteSource = (cx: PaletteContext) => PaletteRow[];

export type EntitySectionProps = { ws: string; project: string; kind: string; entityId: string };

/**
 * A panel a module adds to another module's entity page (the scripts bound to a form). The page renders
 * the sections whose `kind` matches and never imports the module.
 */
export type EntitySection = {
  key: string;
  /** The tab's name on the entity page. */
  label: string;
  icon: ModuleIcon;
  /** The entity kind it fits, such as `forms.form`. */
  kind: string;
  component: () => Promise<{ default: Component<EntitySectionProps> }>;
  adminOnly?: boolean;
};

export type WebModule = {
  name: string;
  /** The workspace feature that turns the module on and off. Core has none. A module with one hides its links while it is off. */
  feature?: string;
  routes: WebRoute[];
  nav: NavItem[];
  palette?: PaletteSource;
  entitySections?: EntitySection[];
};

/** Typed identity, so module files are checked against `WebModule`. */
export function defineWebModule(module: WebModule): WebModule {
  return module;
}
