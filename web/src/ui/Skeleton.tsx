import { For } from "solid-js";

/** Placeholder lines for a first load. A skeleton holds the room of what it stands for; a spinner would not. */
export function Skeleton(props: { lines?: number }) {
  return (
    <div class="skeleton-lines" aria-hidden="true">
      <For each={Array.from({ length: props.lines ?? 3 }, (_, i) => i)}>
        {() => <span class="skeleton" />}
      </For>
    </div>
  );
}

/** The page-shaped placeholder shown while a page's code loads. */
export function PageSkeleton() {
  return (
    <main class="page" aria-busy="true" aria-label="Loading">
      <div class="page-head">
        <span class="skeleton page-skeleton-title" />
      </div>
      <div class="section">
        <Skeleton lines={4} />
      </div>
    </main>
  );
}
