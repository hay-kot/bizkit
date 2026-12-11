import { For, Show } from "solid-js";
import { CloseIcon, ErrorIcon, InfoIcon, OkIcon } from "./icons";
import { dismiss, toasts } from "./toastStore";

/** Renders the toasts raised with `toast()`. Mount it once, in the app. */
export function Toaster() {
  return (
    <div class="toasts" role="status" aria-live="polite">
      <For each={toasts()}>
        {(item) => (
          <div
            data-toast={item.id}
            class={{
              toast: true,
              "is-error": item.tone === "error",
              "is-ok": item.tone === "ok",
            }}
          >
            <span class="toast-icon">
              {item.tone === "error" ? (
                <ErrorIcon aria-hidden="true" />
              ) : item.tone === "ok" ? (
                <OkIcon aria-hidden="true" />
              ) : (
                <InfoIcon aria-hidden="true" />
              )}
            </span>
            <div class="toast-text">
              <div class="toast-title">{item.title}</div>
              <Show when={item.body}>
                <p class="toast-body">{item.body}</p>
              </Show>
            </div>
            <button
              type="button"
              class="quiet toast-x"
              aria-label="Dismiss"
              onClick={() => dismiss(item.id)}
            >
              <CloseIcon aria-hidden="true" />
            </button>
          </div>
        )}
      </For>
    </div>
  );
}
