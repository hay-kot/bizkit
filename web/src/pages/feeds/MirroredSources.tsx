import { createLoad } from "../../load";
import { follow } from "../../router";
import { EmptyState } from "../../ui/EmptyState";
import { Table } from "../../ui/Table";
import { type FeedSource, feedsApi } from "./api";
import { sourceHref } from "./mirror";

/** Where a feed's mirrored events come from. Read-only: a source is added from its own page. */
export function MirroredSources(props: { ws: string; p: string; feedId: string }) {
  const loaded = createLoad(
    () => `${props.ws}/${props.p}/${props.feedId}`,
    async () => (await feedsApi.sources(props.ws, props.p, props.feedId)).items,
  );
  return (
    <div class="block">
      <h2>Mirrored sources</h2>
      <p class="fine">
        Records these sources capture are also stored here as events. Add a source from its own
        page, such as a form's Feed tab.
      </p>
      <Table<FeedSource>
        label="Mirrored sources"
        rows={loaded.data()}
        error={loaded.error()}
        empty={
          <EmptyState title="No mirrored sources">
            Only deliveries to the ingest URL show up here.
          </EmptyState>
        }
        columns={[
          {
            key: "kind",
            label: "Kind",
            width: "minmax(0, 2fr)",
            cell: (source) => <code>{source.source_kind}</code>,
          },
          {
            key: "id",
            label: "ID",
            width: "minmax(0, 4fr)",
            cell: (source) => {
              const href = sourceHref(source.source_kind, source.source_id, props);
              return href ? (
                <a href={href} onClick={(e) => follow(e, href)}>
                  {source.source_id}
                </a>
              ) : (
                <code>{source.source_id}</code>
              );
            },
          },
        ]}
      />
    </div>
  );
}
