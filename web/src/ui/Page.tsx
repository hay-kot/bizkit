import { Dynamic, type JSX } from "@solidjs/web";
import type { ParentProps } from "solid-js";
import { Show } from "solid-js";
import type { Icon } from "./icons";

/**
 * A page: a head with its title and, at its right, the page's main actions; then one section for its content.
 * Pages are one column, at most `--content-max` wide and centred beside the sidebar.
 */
export function Page(
  props: ParentProps<{ title: string; lede?: string; actions?: JSX.Element; icon?: Icon }>,
) {
  return (
    <main class="page">
      <header class="page-head">
        <div class="page-head-row">
          <div class="page-title">
            <Show when={props.icon}>
              <span class="page-icon">
                <Dynamic component={props.icon} size={18} aria-hidden="true" />
              </span>
            </Show>
            <h1>{props.title}</h1>
          </div>
          <Show when={props.actions}>
            <div class="page-actions">{props.actions}</div>
          </Show>
        </div>
        <Show when={props.lede}>
          <p class="lede">{props.lede}</p>
        </Show>
      </header>
      <section class="section">{props.children}</section>
    </main>
  );
}
