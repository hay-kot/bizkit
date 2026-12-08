import { For, Show } from "solid-js";
import { dismiss, toasts } from "./toastStore";

/** Renders the toasts raised with `toast()`. Mount it once, in the app. */
export function Toaster() {
  return (
    <div class="toasts" role="status" aria-live="polite">
      <For each={toasts()}>
        {(item) => (
          <div
            class={{
              toast: true,
              "is-error": item.tone === "error",
              "is-ok": item.tone === "ok",
            }}
          >
            <div class="toast-text">
              <div class="toast-title">{item.title}</div>
              <Show when={item.body}>
                <p class="toast-body">{item.body}</p>
              </Show>
            </div>
            <button
              type="button"
              class="quiet"
              aria-label="Dismiss"
              onClick={() => dismiss(item.id)}
            >
              ×
            </button>
          </div>
        )}
      </For>
    </div>
  );
}
