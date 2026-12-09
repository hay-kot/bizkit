import { Show, createSignal } from "solid-js";
import { EmptyState } from "../../ui/EmptyState";
import { SidePanel } from "../../ui/SidePanel";
import { Table } from "../../ui/Table";
import type { FeedEvent } from "./api";
import { createEventStream } from "./eventStream";
import { EventPanel } from "./EventPanel";
import { receivedAt } from "./model";

const PANEL = { key: "feed-event", side: "right", default: 440, min: 280, maxShare: 0.6 } as const;

/** A feed's events, oldest first, live while the tab is open, with a "Load more" button and a side panel for the one picked. */
export function Events(props: { ws: string; p: string; id: string }) {
  const stream = createEventStream(() => props);
  const [open, setOpen] = createSignal<FeedEvent | undefined>(undefined);

  return (
    <div class="block">
      <div class="runs-head">
        <h2>Events</h2>
      </div>
      <p class="fine" aria-live="polite">
        {stream.problem()
          ? `Can't reach the server (${stream.problem()}). Trying again.`
          : "Live: new events appear here as they arrive."}
      </p>
      <div class="with-panel">
        <div class="panel-main">
          <Table<FeedEvent>
            label="Events"
            rows={stream.items()}
            empty={
              <EmptyState title="No events yet">
                Deliveries to this feed's URL show up here as they arrive.
              </EmptyState>
            }
            columns={[
              { key: "seq", label: "Seq", width: "70px", end: true, cell: (e) => String(e.seq) },
              {
                key: "received",
                label: "Received",
                width: "minmax(0, 2fr)",
                cell: (e) => (
                  <button
                    type="button"
                    class="link"
                    aria-pressed={open()?.id === e.id ? "true" : "false"}
                    onClick={() => setOpen(open()?.id === e.id ? undefined : e)}
                  >
                    {receivedAt(e.received_at)}
                  </button>
                ),
              },
              {
                key: "provider",
                label: "Event ID",
                width: "minmax(0, 3fr)",
                cell: (e) => <span class="mono-cell">{e.provider_event_id ?? ""}</span>,
              },
              {
                key: "type",
                label: "Content type",
                width: "minmax(0, 2fr)",
                cell: (e) => e.content_type ?? "",
              },
            ]}
          />
          <Show when={stream.more()}>
            <div class="more-row">
              <button
                type="button"
                class="quiet"
                disabled={!!stream.loadMore.working()}
                onClick={() => void stream.loadMore.run()}
              >
                {stream.loadMore.working() ?? "Load more"}
              </button>
              <Show when={stream.loadMore.error()}>
                <p class="error" role="alert">
                  {stream.loadMore.error()}
                </p>
              </Show>
            </div>
          </Show>
        </div>
        <Show when={open()}>
          {(event) => (
            <SidePanel spec={PANEL} label="Event details">
              <EventPanel event={event()} onClose={() => setOpen(undefined)} />
            </SidePanel>
          )}
        </Show>
      </div>
    </div>
  );
}
