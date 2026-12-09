import { For, Show } from "solid-js";
import { api } from "../../api";
import { formatTime } from "../../format";
import { createLoad } from "../../load";
import { Skeleton } from "../../ui/Skeleton";
import { STATUS_WORDS, formatDuration, outputText } from "./model";

/** One run in full: how it ended, the error, what it returned and what it logged. */
export function RunPanel(props: {
  ws: string;
  p: string;
  id: string;
  runId: string;
  onClose: () => void;
}) {
  const run = createLoad(
    () => props.runId,
    (runId) => api.run(props.ws, props.p, props.id, runId),
  );
  return (
    <div class="run-panel">
      <div class="run-panel-head">
        <h3>Run details</h3>
        <button type="button" class="quiet" onClick={props.onClose}>
          Close
        </button>
      </div>
      <Show
        when={!run.error()}
        fallback={
          <p class="error" role="alert">
            {run.error()}
          </p>
        }
      >
        <Show when={run.data()} fallback={<Skeleton lines={5} />}>
          {(r) => (
            <>
              <dl class="facts">
                <dt>status</dt>
                <dd>{STATUS_WORDS[r().status]}</dd>
                <dt>time</dt>
                <dd>{formatTime(r().created_at)}</dd>
                <dt>duration</dt>
                <dd>{formatDuration(r().duration_ms)}</dd>
              </dl>
              <Show when={r().error}>
                <h4>error</h4>
                <pre class="run-text" tabindex="0" aria-label="Error">
                  {r().error}
                </pre>
              </Show>
              <h4>output</h4>
              <pre class="run-text" tabindex="0" aria-label="Output">
                {outputText(r().output) || "Nothing returned."}
              </pre>
              <h4>logs</h4>
              <Show
                when={r().logs.length > 0}
                fallback={
                  <pre class="run-text" tabindex="0" aria-label="Logs">
                    Nothing logged.
                  </pre>
                }
              >
                <pre class="run-text" tabindex="0" aria-label="Logs">
                  <For each={r().logs}>{(line) => `${line}\n`}</For>
                </pre>
              </Show>
            </>
          )}
        </Show>
      </Show>
    </div>
  );
}
