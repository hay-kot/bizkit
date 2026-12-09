import { Show, createSignal } from "solid-js";
import { api } from "../../api";
import type { EntitySectionProps } from "../../modules/types";
import { createLoad } from "../../load";
import { follow } from "../../router";
import { EmptyState } from "../../ui/EmptyState";
import { Select } from "../../ui/Select";
import { Skeleton } from "../../ui/Skeleton";
import { Table } from "../../ui/Table";
import { act, createSubmit } from "../../ui/submit";
import { type Feed, feedsApi } from "./api";
import { NEW_FEED, mirrorChoices, mirrorFeedName } from "./mirror";

const enc = encodeURIComponent;

/**
 * The Feed tab of a form: the feeds that store its inbox submissions as events, and a way to add one. Agents
 * read those events through the feed API.
 */
export default function FormMirror(props: EntitySectionProps) {
  const loaded = createLoad(
    () => `${props.ws}/${props.project}/${props.kind}/${props.entityId}`,
    async () => {
      const [feeds, mirrored] = await Promise.all([
        feedsApi.list(props.ws, props.project),
        feedsApi.feedsOfSource(props.ws, props.project, props.kind, props.entityId),
      ]);
      const ids = mirrored.items.map((source) => source.feed_id);
      return {
        feeds: feeds.items,
        mirroring: feeds.items.filter((feed) => ids.includes(feed.id)),
      };
    },
  );
  const [picked, setPicked] = createSignal<string | undefined>(undefined);
  const choices = () => mirrorChoices(loaded.data()?.feeds ?? [], mirroringIds());
  const mirroringIds = () => (loaded.data()?.mirroring ?? []).map((feed) => feed.id);
  // The first feed that is not mirrored yet, or the Create option when there is none.
  const choice = () => {
    const options = choices();
    const value = picked();
    return options.some((option) => option.value === value)
      ? (value as string)
      : (options[0]?.value ?? NEW_FEED);
  };
  const feedPath = (feed: Feed) =>
    `/w/${enc(props.ws)}/p/${enc(props.project)}/feeds/${enc(feed.id)}`;

  const add = createSubmit("Mirroring...", async () => {
    let feedId = choice();
    if (feedId === NEW_FEED) {
      const form = await api.form(props.ws, props.project, props.entityId);
      const created = await feedsApi.create(props.ws, props.project, {
        name: mirrorFeedName(form.name),
        verifier: { kind: "none" },
      });
      feedId = created.id;
    }
    await feedsApi.addSource(props.ws, props.project, feedId, props.kind, props.entityId);
    setPicked(undefined);
    loaded.reload();
  });

  const remove = async (feed: Feed) => {
    const done = await act({
      confirm: {
        title: "Stop mirroring",
        body: `New submissions stop going to ${feed.name}. Events it already stored stay.`,
        action: "Remove",
        danger: true,
      },
      failed: "Couldn't remove the mirror",
      success: `${feed.name} no longer mirrors this form`,
      run: () =>
        feedsApi.removeSource(props.ws, props.project, feed.id, props.kind, props.entityId),
    });
    if (done) loaded.reload();
  };

  return (
    <>
      <div class="block">
        <h2>Feeds that mirror this form</h2>
        <p class="fine">
          Each submission in the inbox is also stored as an event in these feeds, so an agent can
          read the form and webhooks through one API. A spam submission joins them when you mark it
          not spam.
        </p>
        <Show when={loaded.data() || loaded.error()} fallback={<Skeleton lines={3} />}>
          <Table<Feed>
            label="Feeds that mirror this form"
            rows={loaded.data()?.mirroring}
            error={loaded.error()}
            empty={
              <EmptyState title="Not mirrored yet">
                Submissions are only in this form's inbox. Mirror them into a feed to read them from
                the feed API.
              </EmptyState>
            }
            columns={[
              {
                key: "name",
                label: "Feed",
                width: "minmax(0, 3fr)",
                cell: (feed) => (
                  <a href={feedPath(feed)} onClick={(e) => follow(e, feedPath(feed))}>
                    {feed.name}
                  </a>
                ),
              },
              {
                key: "state",
                label: "State",
                width: "minmax(0, 2fr)",
                cell: (feed) => (feed.enabled ? "On" : "Off, stores nothing"),
              },
              {
                key: "actions",
                label: "Actions",
                actions: true,
                width: "120px",
                end: true,
                cell: (feed) => (
                  <span class="row row-end">
                    <button
                      type="button"
                      class="danger"
                      aria-label={`Remove ${feed.name}`}
                      onClick={() => void remove(feed)}
                    >
                      Remove
                    </button>
                  </span>
                ),
              },
            ]}
          />
        </Show>
      </div>
      <div class="block">
        <h2>Mirror into a feed</h2>
        <div class="stack form-column">
          <label class="field">
            <span>feed</span>
            <Select
              label="Feed"
              value={choice()}
              options={choices()}
              onChange={setPicked}
              disabled={!loaded.data() || !!add.working()}
            />
          </label>
          <div class="row">
            <button
              type="button"
              class="primary"
              disabled={!loaded.data() || !!add.working()}
              onClick={() => void add.run()}
            >
              {add.working() ?? "Mirror"}
            </button>
          </div>
          <Show when={add.error()}>
            <p class="error" role="alert">
              {add.error()}
            </p>
          </Show>
        </div>
      </div>
    </>
  );
}
