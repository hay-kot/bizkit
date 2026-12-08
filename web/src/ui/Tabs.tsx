import { For } from "solid-js";

export type TabItem<T extends string> = { id: T; label: string };

/** Tabs between a page's views. Left and Right move through them, Home and End jump to the first and last. */
export function Tabs<T extends string>(props: {
  label: string;
  items: TabItem<T>[];
  value: T;
  onChange: (id: T) => void;
}) {
  const move = (event: KeyboardEvent, at: number) => {
    const last = props.items.length - 1;
    const target =
      event.key === "ArrowRight"
        ? (at + 1) % props.items.length
        : event.key === "ArrowLeft"
          ? (at + last) % props.items.length
          : event.key === "Home"
            ? 0
            : event.key === "End"
              ? last
              : undefined;
    const item = target === undefined ? undefined : props.items[target];
    if (!item) return;
    event.preventDefault();
    props.onChange(item.id);
    queueMicrotask(() =>
      (event.currentTarget as HTMLElement | null)?.parentElement
        ?.querySelector<HTMLElement>(`[data-tab="${item.id}"]`)
        ?.focus(),
    );
  };
  return (
    <div class="tabs" role="tablist" aria-label={props.label}>
      <For each={props.items.map((item, at) => ({ item, at }))}>
        {(entry) => (
          <button
            type="button"
            role="tab"
            class="tab"
            data-tab={entry.item.id}
            aria-selected={props.value === entry.item.id ? "true" : "false"}
            tabindex={props.value === entry.item.id ? 0 : -1}
            onClick={() => props.onChange(entry.item.id)}
            onKeyDown={(e) => move(e, entry.at)}
          >
            {entry.item.label}
          </button>
        )}
      </For>
    </div>
  );
}
