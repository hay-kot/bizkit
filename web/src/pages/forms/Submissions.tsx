import { Show, createEffect, createSignal } from "solid-js";
import { type Submission, api } from "../../api";
import { formatTime } from "../../format";
import { createLoad } from "../../load";
import { EmptyState } from "../../ui/EmptyState";
import { SidePanel } from "../../ui/SidePanel";
import { Table } from "../../ui/Table";
import { previewText } from "./model";
import { SubmissionPanel } from "./SubmissionPanel";

const PANEL = {
  key: "form-submission",
  side: "right",
  default: 400,
  min: 280,
  maxShare: 0.6,
} as const;

type Tail = { items: Submission[]; next: string | null };

/** A form's submissions, newest first, a page at a time, with a side panel for the one picked. */
export function Submissions(props: { ws: string; p: string; id: string }) {
  const first = createLoad(
    () => `${props.ws}/${props.p}/${props.id}`,
    () => api.submissions(props.ws, props.p, props.id),
  );
  // Pages after the first. The first page reloads on its own, which drops these.
  const [tail, setTail] = createSignal<Tail | undefined>(undefined);
  const [moreError, setMoreError] = createSignal<string | undefined>(undefined);
  const [loadingMore, setLoadingMore] = createSignal(false);
  const [open, setOpen] = createSignal<string | undefined>(undefined);

  createEffect(
    () => props.id,
    () => {
      setTail(undefined);
      setOpen(undefined);
    },
  );

  const rows = () => {
    const page = first.data();
    return page ? [...page.items, ...(tail()?.items ?? [])] : undefined;
  };
  const before = () => (tail() ? tail()?.next : first.data()?.next_before) ?? undefined;
  const picked = () => rows()?.find((row) => row.id === open());

  const refresh = () => {
    setTail(undefined);
    setMoreError(undefined);
    first.reload();
  };
  const loadMore = async () => {
    const cursor = before();
    if (!cursor || loadingMore()) return;
    setLoadingMore(true);
    setMoreError(undefined);
    try {
      const page = await api.submissions(props.ws, props.p, props.id, cursor);
      setTail({ items: [...(tail()?.items ?? []), ...page.items], next: page.next_before ?? null });
    } catch (failure) {
      setMoreError(failure instanceof Error ? failure.message : String(failure));
    } finally {
      setLoadingMore(false);
    }
  };

  return (
    <div class="block">
      <div class="runs-head">
        <h2>Submissions</h2>
        <button type="button" class="quiet" onClick={refresh}>
          Refresh submissions
        </button>
      </div>
      <div class="with-panel">
        <div class="panel-main">
          <Table<Submission>
            label="Submissions"
            rows={rows()}
            error={first.error()}
            empty={
              <EmptyState title="No submissions yet">
                Posts to this form show up here. The Embed tab has the address and a snippet.
              </EmptyState>
            }
            columns={[
              {
                key: "time",
                label: "Time",
                width: "minmax(0, 2fr)",
                cell: (row) => (
                  <button
                    type="button"
                    class="link"
                    aria-pressed={open() === row.id ? "true" : "false"}
                    onClick={() => setOpen(open() === row.id ? undefined : row.id)}
                  >
                    {formatTime(row.created_at)}
                  </button>
                ),
              },
              {
                key: "status",
                label: "Status",
                width: "90px",
                cell: (row) => (
                  <span class={{ chip: true, "chip-bad": row.status === "spam" }}>
                    {row.status}
                  </span>
                ),
              },
              {
                key: "preview",
                label: "Fields",
                width: "minmax(0, 4fr)",
                cell: (row) => previewText(row.data),
              },
            ]}
          />
          <Show when={moreError()}>
            <p class="error" role="alert">
              {moreError()}
            </p>
          </Show>
          <Show when={before()}>
            <div class="more-row">
              <button
                type="button"
                class="quiet"
                disabled={loadingMore()}
                onClick={() => void loadMore()}
              >
                {loadingMore() ? "Loading..." : "Load more"}
              </button>
            </div>
          </Show>
        </div>
        <Show when={picked()}>
          {(submission) => (
            <SidePanel spec={PANEL} label="Submission details">
              <SubmissionPanel submission={submission()} onClose={() => setOpen(undefined)} />
            </SidePanel>
          )}
        </Show>
      </div>
    </div>
  );
}
