/**
 * An on/off control. On and off are a switch, never a checkbox. Tab reaches it, Space and Enter flip it, and a
 * disabled one stays in place, faded, with `why` as its tooltip. The label goes after it.
 */
export function Switch(props: {
  checked: boolean;
  onChange: (on: boolean) => void;
  label: string;
  disabled?: boolean;
  /** Why it can't be flipped now. */
  why?: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      class="switch"
      aria-checked={props.checked ? "true" : "false"}
      disabled={!!props.disabled}
      title={props.disabled ? props.why : undefined}
      onClick={() => props.onChange(!props.checked)}
    >
      <span class="switch-track" aria-hidden="true">
        <span class="switch-knob" />
      </span>
      <span>{props.label}</span>
    </button>
  );
}
