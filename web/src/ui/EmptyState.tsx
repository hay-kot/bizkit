import type { JSX } from "@solidjs/web";
import { Show } from "solid-js";

/** What a page or list says when it has nothing to show: what is missing, then what to do about it. */
export function EmptyState(props: { title: string; children?: JSX.Element; action?: JSX.Element }) {
  return (
    <div class="empty">
      <h2>{props.title}</h2>
      <Show when={props.children}>
        <p>{props.children}</p>
      </Show>
      <Show when={props.action}>
        <div class="actions">{props.action}</div>
      </Show>
    </div>
  );
}
