import { Show } from "solid-js";
import { createCopy } from "./copy";
import { CopyIcon, OkIcon } from "./icons";

/**
 * A quiet button that copies `value`. With `text` it shows that word beside the icon; without, it is an icon
 * alone and `label` is its name and its tooltip.
 */
export function CopyButton(props: { value: string; label: string; text?: string }) {
  const { copied, copy } = createCopy(() => props.value);
  return (
    <button
      type="button"
      class={props.text ? "quiet with-icon" : "quiet icon-button copy-icon"}
      aria-label={props.text ? undefined : props.label}
      title={props.label}
      onClick={() => void copy()}
    >
      {copied() ? (
        <OkIcon size={14} aria-hidden="true" />
      ) : (
        <CopyIcon size={14} aria-hidden="true" />
      )}
      <Show when={props.text}>{copied() ? "Copied" : props.text}</Show>
    </button>
  );
}
