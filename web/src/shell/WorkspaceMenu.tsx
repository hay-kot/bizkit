import { navigate } from "../router";
import { roleIn, workspaceList } from "../session";
import { DisclosureIcon } from "../ui/icons";
import type { MenuItem } from "../ui/Menu";
import { MenuButton } from "./MenuButton";
import { targets } from "./where";

const enc = encodeURIComponent;

/** The sidebar's top button: the workspace's name, and a menu to switch workspace or reach its settings. */
export function WorkspaceMenu() {
  const ws = () => targets().ws;
  const name = () => (workspaceList() ?? []).find((w) => w.id === ws())?.name;
  const items = (): MenuItem[] => {
    const id = ws();
    const admin = !!id && roleIn(id) === "admin";
    return [
      ...(workspaceList() ?? []).map((w): MenuItem => ({
        label: w.name,
        ...(w.id === id ? { hint: "Current" } : {}),
        run: () => navigate(`/w/${enc(w.id)}`),
      })),
      "divider",
      ...(admin && id
        ? ([
            {
              label: "Workspace settings",
              run: () => navigate(`/w/${enc(id)}/settings?tab=general`),
            },
            { label: "Members", run: () => navigate(`/w/${enc(id)}/settings?tab=members`) },
            "divider",
          ] satisfies MenuItem[])
        : []),
      { label: "All workspaces", run: () => navigate("/") },
      { label: "New workspace", run: () => navigate("/?new=1") },
    ];
  };
  return (
    <MenuButton class="side-ws" label="Workspace" items={items}>
      <span class="side-ws-avatar" aria-hidden="true">
        {(name() ?? "W").charAt(0).toUpperCase()}
      </span>
      <span class="side-ws-name">{name() ?? "Workspaces"}</span>
      <DisclosureIcon size={14} aria-hidden="true" class="chevron caret" />
    </MenuButton>
  );
}
