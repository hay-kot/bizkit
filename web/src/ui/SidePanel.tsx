import { type ParentProps, createSignal } from "solid-js";
import { transition } from "./motion";
import { createSideWidth } from "./SideEdge";
import type { Spec } from "./sideWidth";

/** The room between the page's content and the panel card, in px; it matches `.side-panel`'s margin. */
const GAP = 16;

/**
 * A detail panel on one side of the page. It resizes from its edge (drag, arrow keys, double-click to reset)
 * and keeps its width per `spec.key`. Render it inside a `.with-panel` box beside a `.panel-main` sibling:
 * the box is what the edge is positioned in.
 */
export function SidePanel(props: ParentProps<{ spec: Spec; label: string }>) {
  const { width, Edge } = createSideWidth(props.spec);
  return (
    <>
      <aside class="side-panel" aria-label={props.label} style={{ width: `${width()}px` }}>
        {props.children}
      </aside>
      <Edge label={`Resize ${props.label}`} gap={GAP} />
    </>
  );
}

/** What a page's side panel shows, or undefined while it is shut. A change slides the panel in or out. */
export function createPanelState<T>() {
  const [open, set] = createSignal<T | undefined>(undefined);
  const setOpen = (next: T | undefined) => {
    if (next === open()) return;
    transition("panel", () => set(() => next));
  };
  return [open, setOpen] as const;
}
