import { For } from "solid-js";

export type Option<T extends string> = { value: T; label: string };

/** A choice from a short list. The accessible name is `label`; a form field wraps it in its own visible label. */
export function Select<T extends string>(props: {
  label: string;
  value: T;
  options: Option<T>[];
  onChange: (value: T) => void;
  disabled?: boolean;
}) {
  return (
    <select
      aria-label={props.label}
      disabled={!!props.disabled}
      value={props.value}
      onChange={(e) => props.onChange(e.currentTarget.value as T)}
    >
      <For each={props.options}>
        {(option) => (
          <option value={option.value} selected={option.value === props.value}>
            {option.label}
          </option>
        )}
      </For>
    </select>
  );
}
