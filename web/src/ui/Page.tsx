import type { ParentProps } from "solid-js";
import { Show } from "solid-js";

/** A page: a head with its title, then one section for its content. Pages are full width and one column. */
export function Page(props: ParentProps<{ title: string; lede?: string }>) {
  return (
    <main class="page">
      <header class="page-head">
        <h1>{props.title}</h1>
        <Show when={props.lede}>
          <p class="lede">{props.lede}</p>
        </Show>
      </header>
      <section class="section">{props.children}</section>
    </main>
  );
}
