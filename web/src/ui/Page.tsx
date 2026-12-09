import type { JSX } from "@solidjs/web";
import type { ParentProps } from "solid-js";
import { Show } from "solid-js";

/**
 * A page: a head with its title and, at its right, the page's main actions; then one section for its content.
 * Pages are one column, at most `--content-max` wide and centred beside the sidebar.
 */
export function Page(props: ParentProps<{ title: string; lede?: string; actions?: JSX.Element }>) {
  return (
    <main class="page">
      <header class="page-head">
        <div class="page-head-row">
          <h1>{props.title}</h1>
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
