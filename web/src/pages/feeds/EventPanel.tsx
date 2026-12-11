import { PanelClose } from "../../ui/PanelClose";
import type { FeedEvent } from "./api";
import { HeadersList } from "./HeadersList";
import { bodyText, receivedAt } from "./model";

/** One event in full: when it came, what vouched for it, its headers and its body. */
export function EventPanel(props: { event: FeedEvent; onClose: () => void }) {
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
      <HeadersList headers={props.event.headers} />
      <h4>body</h4>
      <pre class="event-text" tabindex="0" aria-label="Body">
        {bodyText(props.event)}
      </pre>
    </div>
  );
}
