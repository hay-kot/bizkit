import { Show, createSignal } from "solid-js";
import { type ScriptRunSummary, api } from "../../api";
import { formatTime } from "../../format";
import { createLoad } from "../../load";
import { EmptyState } from "../../ui/EmptyState";
import { SidePanel } from "../../ui/SidePanel";
import { Table } from "../../ui/Table";
import { RunPanel } from "./RunPanel";
import { STATUS_WORDS, attemptWords, causeWords, formatDuration } from "./model";

const PANEL = { key: "script-run", side: "right", default: 400, min: 280, maxShare: 0.6 } as const;

/** A script's recent runs, newest first, with a refresh button and a side panel for the one picked. */
export function Runs(props: { ws: string; p: string; id: string }) {
  const runs = createLoad(
    () => `${props.ws}/${props.p}/${props.id}`,
    async () => (await api.runs(props.ws, props.p, props.id)).items,
  );
  const [open, setOpen] = createSignal<string | undefined>(undefined);
  return (
    <div class="block">
      <div class="runs-head">
        <h2>Runs</h2>
        <button type="button" class="quiet" onClick={() => runs.reload()}>
          Refresh runs
        </button>
      </div>
      <div class="with-panel">
        <div class="panel-main">
          <Table<ScriptRunSummary>
            label="Runs"
            rows={runs.data()}
            error={runs.error()}
            empty={
              <EmptyState title="No runs yet">
                A run is recorded each time the script runs. Refresh to see new ones.
              </EmptyState>
            }
            columns={[
              {
                key: "time",
                label: "Time",
                width: "minmax(0, 2fr)",
                cell: (run) => (
                  <button
                    type="button"
                    class="link"
                    aria-pressed={open() === run.id ? "true" : "false"}
                    onClick={() => setOpen(open() === run.id ? undefined : run.id)}
                  >
                    {formatTime(run.created_at)}
                  </button>
                ),
              },
              { key: "cause", label: "Cause", width: "90px", cell: (run) => causeWords(run.cause) },
              {
                key: "status",
                label: "Status",
                width: "130px",
                cell: (run) => (
                  <span
                    class={{
                      chip: true,
                      "chip-ok": run.status === "ok",
                      "chip-bad": run.status !== "ok",
                    }}
                  >
                    {STATUS_WORDS[run.status]}
                  </span>
                ),
              },
              {
                key: "attempt",
                label: "Attempt",
                width: "80px",
                end: true,
                cell: (run) => attemptWords(run.attempt),
              },
              {
                key: "duration",
                label: "Duration",
                width: "90px",
                end: true,
                cell: (run) => formatDuration(run.duration_ms),
              },
            ]}
          />
        </div>
        <Show when={open()}>
          {(runId) => (
            <SidePanel spec={PANEL} label="Run details">
              <RunPanel
                ws={props.ws}
                p={props.p}
                id={props.id}
                runId={runId()}
                onClose={() => setOpen(undefined)}
              />
            </SidePanel>
          )}
        </Show>
      </div>
    </div>
  );
}
