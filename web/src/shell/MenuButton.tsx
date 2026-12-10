import type { JSX } from "@solidjs/web";
import { Show, createSignal } from "solid-js";
import { Menu, type MenuItem, type MenuPlace } from "../ui/Menu";

/**
 * A button that hangs a menu below itself. A second click on it closes the menu: the menu closes on any press
 * outside it, the button's own press included, so the button remembers whether the menu was open when pressed.
 */
export function MenuButton(props: {
  class: string;
  /** The menu's accessible name. */
  label: string;
  items: () => MenuItem[];
  children: JSX.Element;
  disabled?: string;
  /** The button's accessible name, when its content is a symbol. */
  name?: string;
}) {
  const [place, setPlace] = createSignal<MenuPlace | undefined>(undefined);
  let wasOpen = false;
  return (
    <>
      <button
        type="button"
        class={props.class}
        aria-haspopup="menu"
        aria-label={props.name}
        aria-expanded={place() ? "true" : "false"}
        aria-disabled={props.disabled ? "true" : undefined}
        title={props.disabled}
        onPointerDown={() => {
          wasOpen = place() !== undefined;
        }}
        onClick={(e) => {
          if (props.disabled || wasOpen) return;
          const box = e.currentTarget.getBoundingClientRect();
          setPlace({ below: { left: box.left, top: box.top, bottom: box.bottom } });
        }}
      >
        {props.children}
      </button>
      <Show when={place()}>
        {(at) => (
          <Menu
            label={props.label}
            items={props.items()}
            at={at()}
            onClose={() => setPlace(undefined)}
          />
        )}
      </Show>
    </>
  );
}
