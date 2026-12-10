import type { Rejection } from "./api";
import { headersText, receivedAt } from "./model";
import { PanelClose } from "../../ui/PanelClose";

/** One refused delivery: when it came, why it failed and the headers it carried. */
export function RejectionPanel(props: { rejection: Rejection; onClose: () => void }) {
  return (
    <div class="event-panel">
      <div class="event-panel-head">
        <h3>Refused delivery</h3>
        <PanelClose onClick={props.onClose} />
      </div>
      <dl class="facts">
        <dt>received</dt>
        <dd>{receivedAt(props.rejection.at)}</dd>
        <dt>reason</dt>
        <dd>{props.rejection.reason}</dd>
      </dl>
      <h4>headers</h4>
      <pre class="event-text" tabindex="0" aria-label="Headers">
        {headersText(props.rejection.headers) || "No headers kept."}
      </pre>
    </div>
  );
}
