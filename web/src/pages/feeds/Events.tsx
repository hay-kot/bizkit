import { Show, createSignal } from "solid-js";
import { createLoad } from "../../load";
import { EmptyState } from "../../ui/EmptyState";
import { SidePanel } from "../../ui/SidePanel";
import { Table } from "../../ui/Table";
import { createSubmit } from "../../ui/submit";
import { type FeedEvent, feedsApi } from "./api";
import { EventPanel } from "./EventPanel";
import { receivedAt } from "./model";

const PANEL = { key: "feed-event", side: "right", default: 440, min: 280, maxShare: 0.6 } as const;

/** A feed's events, oldest first, with a refresh button, a "Load more" button and a side panel for the one picked. */
export function Events(props: { ws: string; p: string; id: string }) {
  const first = createLoad(
    () => `${props.ws}/${props.p}/${props.id}`,
    () => feedsApi.events(props.ws, props.p, props.id, 0),
  );
  const [more, setMore] = createSignal<FeedEvent[]>([]);
  const [cursor, setCursor] = createSignal<{ next: number; more: boolean } | undefined>(undefined);
  const [open, setOpen] = createSignal<FeedEvent | undefined>(undefined);

  const rows = () => {
    const page = first.data();
    return page ? [...page.items, ...more()] : undefined;
  };
  const hasMore = () => cursor()?.more ?? first.data()?.more ?? false;
  const nextCursor = () => cursor()?.next ?? first.data()?.next_cursor ?? 0;

  const loadMore = createSubmit("Loading...", async () => {
    const page = await feedsApi.events(props.ws, props.p, props.id, nextCursor());
    setMore((items) => [...items, ...page.items]);
    setCursor({ next: page.next_cursor, more: page.more });
  });

  const refresh = () => {
    setMore([]);
    setCursor(undefined);
    first.reload();
  };

  return (
    <div class="block">
      <div class="runs-head">
        <h2>Events</h2>
        <button type="button" class="quiet" onClick={refresh}>
          Refresh events
        </button>
      </div>
      <div class="with-panel">
        <div class="panel-main">
          <Table<FeedEvent>
            label="Events"
            rows={rows()}
            error={first.error()}
            empty={
              <EmptyState title="No events yet">
                Deliveries to this feed's URL show up here. Refresh to see new ones.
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
          <Show when={hasMore()}>
            <div class="more-row">
              <button
                type="button"
                class="quiet"
                disabled={!!loadMore.working()}
                onClick={() => void loadMore.run()}
              >
                {loadMore.working() ?? "Load more"}
              </button>
              <Show when={loadMore.error()}>
                <p class="error" role="alert">
                  {loadMore.error()}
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
