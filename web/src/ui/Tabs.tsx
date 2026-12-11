import { Dynamic } from "@solidjs/web";
import { For, createEffect } from "solid-js";
import type { Icon } from "./icons";
import { transition } from "./motion";

export type TabItem<T extends string> = { id: T; label: string; icon?: Icon };

/** Tabs between a page's views. Left and Right move through them, Home and End jump to the first and last. */
export function Tabs<T extends string>(props: {
  label: string;
  items: TabItem<T>[];
  value: T;
  onChange: (id: T) => void;
}) {
  const pick = (id: T) => {
    if (id === props.value) return;
    transition("tab", () => props.onChange(id), { named: panelOf(list) });
  };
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
    pick(item.id);
    queueMicrotask(() =>
      (event.currentTarget as HTMLElement | null)?.parentElement
        ?.querySelector<HTMLElement>(`[data-tab="${item.id}"]`)
        ?.focus(),
    );
  };
  let list!: HTMLDivElement;
  let ink!: HTMLSpanElement;
  // One underline for the row, moved under the selected tab, so a change slides it across.
  const place = () => {
    const tab = list.querySelector<HTMLElement>(`[data-tab="${props.value}"]`);
    ink.style.transform = tab
      ? `translateX(${tab.offsetLeft}px) scaleX(${tab.offsetWidth})`
      : "scaleX(0)";
  };
  // A label can change width (a count goes up) and fonts load late: each tab's size moves the underline.
  createEffect(
    () => props.items.map((item) => item.id).join(),
    () => {
      const watch = new ResizeObserver(place);
      for (const tab of list.querySelectorAll(".tab")) watch.observe(tab);
      return () => watch.disconnect();
    },
  );
  // On a phone the row scrolls sideways; a page opened on a later tab must still show that tab. Only the
  // row scrolls, so the page itself never jumps.
  createEffect(
    () => props.value,
    (id) => {
      place();
      const tab = list.querySelector<HTMLElement>(`[data-tab="${id}"]`);
      if (!tab) return;
      const room = list.getBoundingClientRect();
      const box = tab.getBoundingClientRect();
      // Rounded up: scrollLeft drops a fraction, which would leave the tab clipped by part of a pixel.
      if (box.left < room.left) list.scrollLeft -= Math.ceil(room.left - box.left);
      else if (box.right > room.right) list.scrollLeft += Math.ceil(box.right - room.right);
    },
  );
  return (
    <div class="tabs" role="tablist" aria-label={props.label} ref={(el) => (list = el)}>
      <For each={props.items.map((item, at) => ({ item, at }))}>
        {(entry) => (
          <button
            type="button"
            role="tab"
            class="tab"
            data-tab={entry.item.id}
            aria-selected={props.value === entry.item.id ? "true" : "false"}
            tabindex={props.value === entry.item.id ? 0 : -1}
            onClick={() => pick(entry.item.id)}
            onKeyDown={(e) => move(e, entry.at)}
          >
            <Dynamic component={entry.item.icon} aria-hidden="true" />
            {entry.item.label}
          </button>
        )}
      </For>
      <span class="tab-ink" aria-hidden="true" ref={(el) => (ink = el)} />
    </div>
  );
}

/** The tab panel these tabs switch: the next tabpanel after the row or after one of its wrappers. */
function panelOf(list: HTMLElement | undefined) {
  for (let at = list; at; at = at.parentElement ?? undefined) {
    const next = at.nextElementSibling;
    if (next instanceof HTMLElement && next.getAttribute("role") === "tabpanel") return next;
  }
  return undefined;
}
