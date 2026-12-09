import mark from "../assets/bizkit.svg";
import { For, Show, createEffect } from "solid-js";
import { modules, navFor, navHref } from "../modules";
import type { NavItem } from "../modules/types";
import { follow, location, navigate } from "../router";
import {
  account,
  featureOn,
  loadFeatures,
  loadProjects,
  projectsOf,
  signOut,
  workspaceList,
} from "../session";
import type { MenuItem } from "../ui/Menu";
import { act } from "../ui/submit";
import { MenuButton } from "./MenuButton";
import { setPaletteOpen } from "./Palette";
import { here, isAdmin, targets } from "./where";

const isMac = /Mac|iPhone|iPad/.test(globalThis.navigator?.platform ?? "");
const SHORTCUT = isMac ? "⌘K" : "Ctrl K";

/** The links a person can see, project pages first: the section order of the app. */
function links(): NavItem[] {
  const on = (name: string) => featureOn(targets().ws, name);
  return [...navFor("project", modules, on), ...navFor("workspace", modules, on)].filter(
    (item) => !item.adminOnly || isAdmin(),
  );
}

function WorkspaceSwitcher() {
  const current = () => {
    const id = here().ws;
    return (workspaceList() ?? []).find((w) => w.id === id)?.name ?? id ?? "Workspace";
  };
  const items = (): MenuItem[] => [
    ...(workspaceList() ?? []).map((w): MenuItem => ({
      label: w.name,
      run: () => navigate(`/w/${encodeURIComponent(w.id)}/projects`),
    })),
    "divider",
    { label: "All workspaces", run: () => navigate("/") },
  ];
  return (
    <MenuButton class="bar-switch" label="Workspaces" items={items}>
      <span>{current()}</span>
      <span class="caret" aria-hidden="true">
        ▾
      </span>
    </MenuButton>
  );
}

function ProjectSwitcher() {
  const ws = () => targets().ws;
  createEffect(ws, (id) => {
    if (id) void loadProjects(id).catch(() => undefined);
  });
  const current = () => {
    const id = here().p;
    const w = ws();
    return (w ? projectsOf(w)?.find((p) => p.id === id)?.name : undefined) ?? id ?? "Project";
  };
  const items = (): MenuItem[] => {
    const w = ws();
    if (!w) return [];
    const first = navFor("project")[0];
    return (projectsOf(w) ?? []).map((p): MenuItem => ({
      label: p.name,
      run: () =>
        navigate(
          (first && navHref(first, { ws: w, p: p.id })) ?? `/w/${encodeURIComponent(w)}/projects`,
        ),
    }));
  };
  return (
    <MenuButton
      class="bar-switch"
      label="Projects"
      items={items}
      disabled={ws() ? undefined : "Pick a workspace first"}
    >
      <span>{current()}</span>
      <span class="caret" aria-hidden="true">
        ▾
      </span>
    </MenuButton>
  );
}

function NavLinks() {
  createEffect(
    () => targets().ws,
    (id) => {
      if (id) void loadFeatures(id).catch(() => undefined);
    },
  );
  return (
    <nav class="bar-links" aria-label="Pages">
      <For each={links()}>
        {(item) => {
          const href = () => navHref(item, targets());
          return (
            <Show
              when={href()}
              fallback={
                <span
                  class="bar-link"
                  aria-disabled="true"
                  title={
                    item.section === "project" ? "Pick a project first" : "Pick a workspace first"
                  }
                >
                  {item.label}
                </span>
              }
            >
              {(to) => (
                <a
                  class="bar-link"
                  href={to()}
                  aria-current={location().path === to() ? "page" : undefined}
                  onClick={(e) => follow(e, to())}
                >
                  {item.label}
                </a>
              )}
            </Show>
          );
        }}
      </For>
    </nav>
  );
}

/** The sticky top bar. It keeps one height whatever it holds. */
export function Bar() {
  return (
    <header class="band bar-band">
      <div class="wrap bar">
        <a class="brand" href="/" onClick={(e) => follow(e, "/")}>
          <img src={mark} alt="" width="24" height="24" />
          <span>bizkit</span>
        </a>
        <Show when={account()}>
          {(who) => (
            <>
              <div class="bar-switchers">
                <WorkspaceSwitcher />
                <span class="bar-sep" aria-hidden="true">
                  /
                </span>
                <ProjectSwitcher />
              </div>
              <NavLinks />
              <div class="bar-end">
                <button
                  type="button"
                  class="quiet palette-button"
                  title="Search pages and actions"
                  onClick={() => setPaletteOpen(true)}
                >
                  <span>Search</span>
                  <span class="kbd">{SHORTCUT}</span>
                </button>
                <MenuButton
                  class="quiet"
                  label="Account"
                  items={() => [
                    { label: "Account", run: () => navigate("/account") },
                    "divider",
                    {
                      label: "Sign out",
                      run: () => void act({ failed: "Couldn't sign out", run: signOut }),
                    },
                  ]}
                >
                  {who().name || who().email}
                </MenuButton>
              </div>
            </>
          )}
        </Show>
      </div>
    </header>
  );
}
