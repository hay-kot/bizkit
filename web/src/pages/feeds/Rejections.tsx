import { Show, createSignal } from "solid-js";
import { createLoad } from "../../load";
import { EmptyState } from "../../ui/EmptyState";
import { SidePanel } from "../../ui/SidePanel";
import { Table } from "../../ui/Table";
import { type Rejection, feedsApi } from "./api";
import { receivedAt } from "./model";
import { RejectionPanel } from "./RejectionPanel";

const PANEL = {
  key: "feed-rejection",
  side: "right",
  default: 440,
  min: 280,
  maxShare: 0.6,
} as const;

/** The deliveries the verifier refused, newest first. The server keeps the headers and never the body. */
export function Rejections(props: { ws: string; p: string; id: string }) {
  const loaded = createLoad(
    () => `${props.ws}/${props.p}/${props.id}`,
    async () => (await feedsApi.rejections(props.ws, props.p, props.id)).items,
  );
  const [open, setOpen] = createSignal<Rejection | undefined>(undefined);

  return (
    <div class="block">
      <div class="runs-head tight">
        <h2>Rejections</h2>
        <button type="button" class="quiet" onClick={() => loaded.reload()}>
          Refresh rejections
        </button>
      </div>
      <p class="fine">
        Deliveries the verifier refused. Nothing from them is stored as an event, and the body is
        never kept. The newest 50 show.
      </p>
      <div class="with-panel">
        <div class="panel-main">
          <Table<Rejection>
            label="Rejections"
            rows={loaded.data()}
            error={loaded.error()}
            empty={
              <EmptyState title="No refused deliveries">
                A delivery that fails the verifier shows up here with the reason.
              </EmptyState>
            }
            columns={[
              {
                key: "at",
                label: "Received",
                width: "minmax(140px, 2fr)",
                cell: (r) => (
                  <button
                    type="button"
                    class="row-pick"
                    aria-pressed={open()?.id === r.id ? "true" : "false"}
                    onClick={() => setOpen(open()?.id === r.id ? undefined : r)}
                  >
                    {receivedAt(r.at)}
                  </button>
                ),
              },
              { key: "reason", label: "Reason", width: "minmax(0, 5fr)", cell: (r) => r.reason },
            ]}
          />
        </div>
        <Show when={open()}>
          {(rejection) => (
            <SidePanel spec={PANEL} label="Rejection details">
              <RejectionPanel rejection={rejection()} onClose={() => setOpen(undefined)} />
            </SidePanel>
          )}
        </Show>
      </div>
    </div>
  );
}
