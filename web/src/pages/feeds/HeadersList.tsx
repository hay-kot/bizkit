import { For, Show } from "solid-js";
import { CopyButton } from "../../ui/CopyButton";
import { headerEntries, headersText } from "./model";

/**
 * A delivery's headers under a "headers" heading: muted names over mono values, with a button that copies them
 * all as `name: value` lines. A hidden ": " after each name makes a text selection copy the same lines.
 */
export function HeadersList(props: { headers: Record<string, string> }) {
  const entries = () => headerEntries(props.headers);
  return (
    <>
      <div class="panel-subhead">
        <h4>headers</h4>
        <Show when={entries().length > 0}>
          <CopyButton value={headersText(props.headers)} label="Copy all headers" text="Copy all" />
        </Show>
      </div>
      {entries().length === 0 ? (
        <p class="fine">No headers kept.</p>
      ) : (
        // The list scrolls past its max height, so it takes focus for keyboard users.
        <dl class="kv-list" aria-label="Headers" tabindex="0">
          <For each={entries()}>
            {([name, value]) => (
              <div class="kv-row">
                <dt>
                  {name}
                  <span class="sr-only">: </span>
                </dt>
                <dd>{value}</dd>
              </div>
            )}
          </For>
        </dl>
      )}
    </>
  );
}
