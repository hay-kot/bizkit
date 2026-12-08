import type { ParentProps } from "solid-js";
import { createSideWidth } from "./SideEdge";
import type { Spec } from "./sideWidth";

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
      <Edge label={`Resize ${props.label}`} />
    </>
  );
}
