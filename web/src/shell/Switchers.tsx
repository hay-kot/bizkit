import { Show, createEffect, createMemo, createSignal } from "solid-js";
import type { Project } from "../api";
import { navFor, navHref } from "../modules";
import { navigate } from "../router";
import { loadProjects, projectsOf, roleIn, workspaceList } from "../session";
import type { MenuItem } from "../ui/Menu";
import { MenuButton } from "./MenuButton";
import { RenameProject } from "./RenameProject";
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
    ...(here().ws && roleIn(here().ws) === "admin"
      ? [
          {
            label: "Workspace settings",
            run: () => navigate(`/w/${encodeURIComponent(here().ws ?? "")}/settings?tab=general`),
          },
        ]
      : []),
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
  const ws = createMemo(() => targets().ws);
  createEffect(ws, (id) => {
    if (id && projectsOf(id) === undefined) void loadProjects(id).catch(() => undefined);
  });
  // Until the workspace's projects load, the URL's project has an id but no name: a placeholder, not the id.
  const current = () => {
    const id = here().p;
    const w = ws();
    if (!id || !w) return "Project";
    const list = projectsOf(w);
    if (!list) return <span class="skeleton switch-skeleton" />;
    return list.find((p) => p.id === id)?.name ?? id;
  };
  const [renaming, setRenaming] = createSignal<Project | undefined>(undefined);
  const items = (): MenuItem[] => {
    const w = ws();
    if (!w) return [];
    const first = navFor("project")[0];
    const open = projectsOf(w)?.find((p) => p.id === here().p);
    return [
      ...(projectsOf(w) ?? []).map((p): MenuItem => ({
        label: p.name,
        run: () =>
          navigate(
            (first && navHref(first, { ws: w, p: p.id })) ?? `/w/${encodeURIComponent(w)}/projects`,
          ),
      })),
      "divider",
      ...(open ? [{ label: "Rename project", run: () => setRenaming(open) }] : []),
      { label: "All projects", run: () => navigate(`/w/${encodeURIComponent(w)}/projects`) },
    ];
  };
  return (
    <>
      <MenuButton
        class="side-switch"
        label="Projects"
        items={items}
        disabled={ws() ? undefined : "Pick a workspace first"}
      >
        <span>{current()}</span>
        <Caret />
      </MenuButton>
      <Show when={renaming()}>
        {(project) => (
          <RenameProject
            ws={ws() ?? ""}
            project={project()}
            onDone={async () => {
              await loadProjects(ws() ?? "");
              setRenaming(undefined);
            }}
            onCancel={() => setRenaming(undefined)}
          />
        )}
      </Show>
    </>
  );
}
