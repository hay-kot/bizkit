import { Show } from "solid-js";
import { CopyButton } from "../../ui/CopyButton";
import { EmptyState } from "../../ui/EmptyState";
import { SidePanel, createPanelState } from "../../ui/SidePanel";
import { Table } from "../../ui/Table";
import type { FeedEvent } from "./api";
import { createEventStream } from "./eventStream";
import { EventPanel } from "./EventPanel";
import { receivedAt } from "./model";

const PANEL = { key: "feed-event", side: "right", default: 440, min: 280, maxShare: 0.6 } as const;

/** A feed's events, oldest first, live while the tab is open, with a "Load more" button and a side panel for the one picked. */
export function Events(props: { ws: string; p: string; id: string }) {
  const stream = createEventStream(() => props);
  const [open, setOpen] = createPanelState<FeedEvent>();

  return (
    <div class="block">
      <h2>Events</h2>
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
            live
            empty={
              <EmptyState title="No events yet">
                Deliveries to this feed's URL show up here as they arrive.
              </EmptyState>
            }
            columns={[
              { key: "seq", label: "Seq", width: "32px", end: true, cell: (e) => String(e.seq) },
              {
                key: "received",
                label: "Received",
                width: "minmax(140px, 1fr)",
                cell: (e) => (
                  <button
                    type="button"
                    class="row-pick"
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
                width: "minmax(0, 2fr)",
                cell: (e) => (
                  <Show when={e.provider_event_id}>
                    {(id) => (
                      <span class="id-cell">
                        <code class="truncate" title={id()}>
                          {id()}
                        </code>
                        <CopyButton value={id()} label={`Copy event ID ${id()}`} />
                      </span>
                    )}
                  </Show>
                ),
              },
              {
                key: "type",
                label: "Content type",
                width: "minmax(0, 1fr)",
                cell: (e) => (
                  <span class="truncate" title={e.content_type ?? ""}>
                    {e.content_type ?? ""}
                  </span>
                ),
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
