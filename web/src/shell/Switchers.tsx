import { createEffect } from "solid-js";
import { navFor, navHref } from "../modules";
import { navigate } from "../router";
import { loadProjects, projectsOf, workspaceList } from "../session";
import type { MenuItem } from "../ui/Menu";
import { MenuButton } from "./MenuButton";
import { here, targets } from "./where";

function Caret() {
  return (
    <span class="caret" aria-hidden="true">
      ▾
    </span>
  );
}

export function WorkspaceSwitcher() {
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
    <MenuButton class="side-switch" label="Workspaces" items={items}>
      <span>{current()}</span>
      <Caret />
    </MenuButton>
  );
}

export function ProjectSwitcher() {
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
      class="side-switch"
      label="Projects"
      items={items}
      disabled={ws() ? undefined : "Pick a workspace first"}
    >
      <span>{current()}</span>
      <Caret />
    </MenuButton>
  );
}
