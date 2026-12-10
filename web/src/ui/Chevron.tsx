/**
 * A chevron icon drawn in `currentColor`, pointing down. `closed` turns it to point right, as a disclosure
 * arrow does for a collapsed group. It is decoration: the control that holds it carries the name and state.
 */
export function Chevron(props: { closed?: boolean; class?: string }) {
  return (
    <svg
      class={{ chevron: true, "is-closed": !!props.closed, [props.class ?? ""]: !!props.class }}
      viewBox="0 0 16 16"
      width="12"
      height="12"
      fill="none"
      stroke="currentColor"
      stroke-width="1.75"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
    >
      <path d="M4 6l4 4 4-4" />
    </svg>
  );
}
