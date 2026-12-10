import { For } from "solid-js";
import { CopyButton } from "../../ui/CopyButton";
import { PanelClose } from "../../ui/PanelClose";
import type { FeedEvent } from "./api";
import { bodyText, headerEntries, headersText, receivedAt } from "./model";

/** One event in full: when it came, what vouched for it, its headers and its body. */
export function EventPanel(props: { event: FeedEvent; onClose: () => void }) {
  const headers = () => headerEntries(props.event.headers);
  return (
    <div class="event-panel">
      <div class="event-panel-head">
        <h3>Event {props.event.seq}</h3>
        <PanelClose onClick={props.onClose} />
      </div>
      <dl class="facts">
        <dt>received</dt>
        <dd>{receivedAt(props.event.received_at)}</dd>
        <dt>origin</dt>
        <dd>
          <span class="chip chip-mono">{props.event.origin}</span>
        </dd>
        <dt>method</dt>
        <dd>
          <span class="chip chip-mono">{props.event.method}</span>
        </dd>
        <dt>verified by</dt>
        <dd>
          <code>{props.event.verified_by}</code>
        </dd>
      </dl>
      <div class="panel-subhead">
        <h4>headers</h4>
        <CopyButton
          value={headersText(props.event.headers)}
          label="Copy all headers"
          text="Copy all"
        />
      </div>
      {headers().length === 0 ? (
        <p class="fine">No headers kept.</p>
      ) : (
        <dl class="kv-list" aria-label="Headers" tabindex="0">
          <For each={headers()}>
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
      <h4>body</h4>
      <pre class="event-text" tabindex="0" aria-label="Body">
        {bodyText(props.event)}
      </pre>
    </div>
  );
}
