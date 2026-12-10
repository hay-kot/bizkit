import { Show, createEffect, onSettled } from "solid-js";
import { location, navigate } from "../router";
import { account, signOut } from "../session";
import { createSideWidth } from "../ui/SideEdge";
import { act } from "../ui/submit";
import { MenuButton } from "./MenuButton";
import { SideNav } from "./SideNav";
import { ProjectSwitcher, WorkspaceSwitcher } from "./Switchers";
import { Brand, SearchButton } from "./parts";
import { DRAWER_QUERY, closeDrawer, drawerOpen } from "./drawer";
import { Skeleton } from "../ui/Skeleton";

export const SIDEBAR = {
  key: "sidebar",
  side: "left",
  default: 240,
  min: 200,
  maxShare: 0.3,
} as const;

/**
 * The left sidebar: full height, sticky, with its own scroll. It renders beside the page inside `.shell`, which is
 * the box its resize edge measures. On a phone the same element is a drawer over the page.
 */
export function Sidebar() {
  const { width, Edge } = createSideWidth(SIDEBAR);
  let side!: HTMLElement;

  onSettled(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape" && drawerOpen()) closeDrawer();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });
  // A drawer left open while the window widens would come back by itself the next time it narrows.
  onSettled(() => {
    const narrow = window.matchMedia(DRAWER_QUERY);
    const onChange = () => {
      if (!narrow.matches) closeDrawer(false);
    };
    narrow.addEventListener("change", onChange);
    return () => narrow.removeEventListener("change", onChange);
  });
  createEffect(
    () => location().path,
    () => closeDrawer(),
  );
  createEffect(drawerOpen, (open) => {
    if (open) side.querySelector<HTMLElement>("a, button")?.focus();
  });

  return (
    <>
      <aside
        id="sidebar"
        ref={(el) => (side = el)}
        class={{ "side-col": true, "is-open": drawerOpen() }}
        aria-label="Sidebar"
        style={{ width: `${width()}px` }}
      >
        <div class="sidebar">
          <Brand />
          <div class="side-switchers">
            <WorkspaceSwitcher />
            <ProjectSwitcher />
          </div>
          <SearchButton class="quiet side-search" />
          <SideNav />
          <div class="side-foot">
            <Show when={account()}>
              {(who) => (
                <MenuButton
                  class="quiet side-account"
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
                  <span>{who().name || who().email}</span>
                </MenuButton>
              )}
            </Show>
          </div>
        </div>
      </aside>
      <Show when={drawerOpen()}>
        <div class="scrim" aria-hidden="true" onClick={() => closeDrawer()} />
      </Show>
      <Edge label="Resize sidebar" />
    </>
  );
}

/**
 * The sidebar's place while the first GET /me is out, at the width the sidebar will have, so the page beside it
 * does not move when the account arrives. A signed-out person sees it go.
 */
export function SidebarFrame() {
  const { width } = createSideWidth(SIDEBAR);
  return (
    <div class="side-col" aria-hidden="true" style={{ width: `${width()}px` }}>
      <div class="sidebar">
        <Brand />
        <Skeleton lines={2} />
        <Skeleton lines={5} />
      </div>
    </div>
  );
}
