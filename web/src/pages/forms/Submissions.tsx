import { Show, createEffect, createSignal } from "solid-js";
import { type Form, type Submission, type SubmissionStatus, api } from "../../api";
import { formatTime } from "../../format";
import { createLoad } from "../../load";
import { EmptyState } from "../../ui/EmptyState";
import { SidePanel, createPanelState } from "../../ui/SidePanel";
import { act } from "../../ui/submit";
import { Tabs } from "../../ui/Tabs";
import { Table } from "../../ui/Table";
import { exportPath, previewText } from "./model";
import { SubmissionPanel } from "./SubmissionPanel";

const PANEL = {
  key: "form-submission",
  side: "right",
  default: 400,
  min: 280,
  maxShare: 0.6,
} as const;

type Tail = { items: Submission[]; next: string | null };

/**
 * A form's submissions, newest first, a page at a time: the inbox or the spam folder, with a side panel for the
 * one picked. `onChanged` runs when a move or delete changes the form's counts.
 */
export function Submissions(props: { ws: string; p: string; form: Form; onChanged: () => void }) {
  const [status, setStatus] = createSignal<SubmissionStatus>("inbox");
  const id = () => props.form.id;
  const first = createLoad(
    () => `${props.ws}/${props.p}/${id()}/${status()}`,
    () => api.submissions(props.ws, props.p, id(), status()),
  );
  // Pages after the first. The first page reloads on its own, which drops these.
  const [tail, setTail] = createSignal<Tail | undefined>(undefined);
  const [moreError, setMoreError] = createSignal<string | undefined>(undefined);
  const [loadingMore, setLoadingMore] = createSignal(false);
  const [open, setOpen] = createPanelState<string>();

  createEffect(
    () => `${id()}/${status()}`,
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
  const changed = () => {
    setOpen(undefined);
    refresh();
    props.onChanged();
  };
  const moveTo = async (row: Submission, to: SubmissionStatus) => {
    const done = await act({
      failed: to === "spam" ? "Couldn't mark it as spam" : "Couldn't move it to the inbox",
      run: () => api.setSubmissionStatus(props.ws, props.p, id(), row.id, to),
    });
    if (done) changed();
  };
  const remove = async (row: Submission) => {
    const done = await act({
      confirm: {
        title: "Delete submission",
        body: "This submission will be deleted. This can't be undone.",
        action: "Delete submission",
        danger: true,
      },
      failed: "Couldn't delete the submission",
      run: () => api.deleteSubmission(props.ws, props.p, id(), row.id),
    });
    if (done) changed();
  };
  const loadMore = async () => {
    const cursor = before();
    if (!cursor || loadingMore()) return;
    setLoadingMore(true);
    setMoreError(undefined);
    try {
      const page = await api.submissions(props.ws, props.p, id(), status(), cursor);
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
        <div class="row">
          <a class="quiet" href={exportPath(props.ws, props.p, id(), status())} download>
            Export CSV
          </a>
          <button type="button" class="quiet" onClick={refresh}>
            Refresh submissions
          </button>
        </div>
      </div>
      <div class="submission-tools">
        <Tabs
          label="Submission folders"
          items={[
            { id: "inbox", label: `Inbox (${props.form.counts.inbox})` },
            { id: "spam", label: `Spam (${props.form.counts.spam})` },
          ]}
          value={status()}
          onChange={setStatus}
        />
      </div>
      <div class="with-panel" role="tabpanel" aria-label={status() === "spam" ? "Spam" : "Inbox"}>
        <div class="panel-main">
          <Table<Submission>
            label="Submissions"
            rows={rows()}
            error={first.error()}
            empty={
              status() === "spam" ? (
                <EmptyState title="No spam">
                  Posts that fail the bot check or a script land here. Nothing has so far.
                </EmptyState>
              ) : (
                <EmptyState title="No submissions yet">
                  Posts to this form show up here. The Embed tab has the address and a snippet.
                </EmptyState>
              )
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
              ...(status() === "spam"
                ? [
                    {
                      key: "reason",
                      label: "Reason",
                      width: "minmax(0, 2fr)",
                      cell: (row: Submission) => row.spam_reason ?? "",
                    },
                  ]
                : []),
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
              <SubmissionPanel
                submission={submission()}
                onClose={() => setOpen(undefined)}
                onStatus={(to) => void moveTo(submission(), to)}
                onDelete={() => void remove(submission())}
              />
            </SidePanel>
          )}
        </Show>
      </div>
    </div>
  );
}
