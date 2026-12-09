import type { FeedEvent } from "./api";
import { bodyText, headersText, receivedAt } from "./model";

/** One event in full: when it came, what vouched for it, its headers and its body. */
export function EventPanel(props: { event: FeedEvent; onClose: () => void }) {
  return (
    <div class="event-panel">
      <div class="event-panel-head">
        <h3>Event {props.event.seq}</h3>
        <button type="button" class="quiet" onClick={props.onClose}>
          Close
        </button>
      </div>
      <dl class="facts">
        <dt>received</dt>
        <dd>{receivedAt(props.event.received_at)}</dd>
        <dt>origin</dt>
        <dd>{props.event.origin}</dd>
        <dt>method</dt>
        <dd>{props.event.method}</dd>
        <dt>verified by</dt>
        <dd>{props.event.verified_by}</dd>
      </dl>
      <h4>headers</h4>
      <pre class="event-text" tabindex="0" aria-label="Headers">
        {headersText(props.event.headers) || "No headers kept."}
      </pre>
      <h4>body</h4>
      <pre class="event-text" tabindex="0" aria-label="Body">
        {bodyText(props.event)}
      </pre>
    </div>
  );
}
