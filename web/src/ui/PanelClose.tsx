import { CloseIcon } from "./icons";

/** The X at the top right of a side panel. Its name is "Close"; the panel's own label says what closes. */
export function PanelClose(props: { onClick: () => void }) {
  return (
    <button
      type="button"
      class="quiet icon-button"
      aria-label="Close"
      title="Close"
      onClick={() => props.onClick()}
    >
      <CloseIcon aria-hidden="true" />
    </button>
  );
}
