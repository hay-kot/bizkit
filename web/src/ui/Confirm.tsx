import { Show } from "solid-js";
import { pendingConfirm } from "./confirmStore";
import { Dialog } from "./Dialog";

/** Renders the question raised with `confirm()`. Mount it once, in the app. */
export function ConfirmHost() {
  return (
    <Show when={pendingConfirm()}>
      {(ask) => (
        <Dialog
          title={ask().title}
          primary={ask().action}
          danger={!!ask().danger}
          narrow
          onPrimary={() => ask().resolve(true)}
          onCancel={() => ask().resolve(false)}
        >
          <p>{ask().body}</p>
        </Dialog>
      )}
    </Show>
  );
}
