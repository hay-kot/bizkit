import { For, Show } from "solid-js";
import type { Submission, SubmissionStatus } from "../../api";
import { formatTime } from "../../format";
import { valueText } from "./model";

/** One submission in full: every field, how it was sent and, for spam, why it was flagged, with its actions. */
export function SubmissionPanel(props: {
  submission: Submission;
  onClose: () => void;
  onStatus: (status: SubmissionStatus) => void;
  onDelete: () => void;
}) {
  const fields = () => Object.entries(props.submission.data);
  return (
    <div class="detail-panel">
      <div class="detail-panel-head">
        <h3>Submission details</h3>
        <button type="button" class="quiet" onClick={props.onClose}>
          Close
        </button>
      </div>
      <div class="panel-actions">
        <Show
          when={props.submission.status === "inbox"}
          fallback={
            <button type="button" class="quiet" onClick={() => props.onStatus("inbox")}>
              Not spam
            </button>
          }
        >
          <button type="button" class="quiet" onClick={() => props.onStatus("spam")}>
            Mark as spam
          </button>
        </Show>
        <button type="button" class="danger" onClick={props.onDelete}>
          Delete
        </button>
      </div>
      <dl class="facts">
        <dt>status</dt>
        <dd>{props.submission.status}</dd>
        <dt>time</dt>
        <dd>{formatTime(props.submission.created_at)}</dd>
        <Show when={props.submission.spam_reason}>
          {(reason) => (
            <>
              <dt>flagged</dt>
              <dd>{reason()}</dd>
            </>
          )}
        </Show>
        <dt>user agent</dt>
        <dd>{props.submission.user_agent || "Not sent"}</dd>
        <dt>referer</dt>
        <dd>{props.submission.referer || "Not sent"}</dd>
      </dl>
      <h4>fields</h4>
      <Show when={fields().length > 0} fallback={<p class="field-hint">No fields were kept.</p>}>
        <dl class="facts" aria-label="Fields">
          <For each={fields()}>
            {([name, value]) => (
              <>
                <dt>{name}</dt>
                <dd>{valueText(value)}</dd>
              </>
            )}
          </For>
        </dl>
      </Show>
    </div>
  );
}
