import { Show, createSignal } from "solid-js";
import { api } from "../api";
import { createLoad } from "../load";
import { follow, navigate } from "../router";
import { EmptyState } from "../ui/EmptyState";
import { useCreateIntent } from "../ui/intent";
import { AddIcon, FeedsIcon, OkIcon } from "../ui/icons";
import { Page } from "../ui/Page";
import { Table } from "../ui/Table";
import { type Feed, feedsApi } from "./feeds/api";
import { CreateFeed } from "./feeds/CreateFeed";
import { feedIds } from "./feeds/ids";
import { verifierLabel } from "./feeds/model";
import "../styles/feeds.css";

const enc = encodeURIComponent;

export default function Feeds() {
  const loaded = createLoad(
    () => {
      const at = feedIds();
      return at ? `${at.ws}/${at.p}` : undefined;
    },
    async () => {
      const at = feedIds();
      if (!at) return [];
      return (await feedsApi.list(at.ws, at.p)).items;
    },
  );
  const [creating, setCreating] = createSignal(false);
  const [secretNames, setSecretNames] = createSignal<string[]>([]);
  useCreateIntent(() => void openCreate());

  const openCreate = async () => {
    const at = feedIds();
    if (at) {
      try {
        setSecretNames((await api.secrets(at.ws, at.p)).items.map((s) => s.name));
      } catch {
        setSecretNames([]);
      }
    }
    setCreating(true);
  };

  const feedPath = (id: string) => {
    const at = feedIds();
    return at ? `/w/${enc(at.ws)}/p/${enc(at.p)}/feeds/${enc(id)}` : "#";
  };

  const newButton = (
    <button type="button" class="primary with-icon" onClick={() => void openCreate()}>
      <AddIcon aria-hidden="true" />
      New feed
    </button>
  );

  return (
    <Page
      icon={FeedsIcon}
      title="Feeds"
      lede="A feed is a URL that takes webhooks, checks their signature and keeps each one as an event you can read later."
      actions={newButton}
    >
      <Table<Feed>
        label="Feeds"
        rows={loaded.data()}
        error={loaded.error()}
        empty={
          <EmptyState title="No feeds yet" action={newButton}>
            Create a feed, give its URL to a sender such as GitHub, and its deliveries show up as
            events.
          </EmptyState>
        }
        columns={[
          {
            key: "name",
            label: "Name",
            width: "minmax(0, 3fr)",
            cell: (f) => (
              <a href={feedPath(f.id)} onClick={(e) => follow(e, feedPath(f.id))}>
                {f.name}
              </a>
            ),
          },
          {
            key: "verifier",
            label: "Verifier",
            width: "minmax(0, 1fr)",
            cell: (f) => verifierLabel(f.verifier),
          },
          {
            key: "state",
            label: "State",
            width: "110px",
            end: true,
            cell: (f) => (
              <span class={{ chip: true, "chip-accent": f.enabled }}>
                <Show when={f.enabled}>
                  <OkIcon size={12} aria-hidden="true" />
                </Show>
                {f.enabled ? "Enabled" : "Disabled"}
              </span>
            ),
          },
        ]}
      />
      <Show when={creating()}>
        <CreateFeed
          ws={feedIds()?.ws ?? ""}
          p={feedIds()?.p ?? ""}
          secretNames={secretNames()}
          onCancel={() => setCreating(false)}
          onDone={(id) => {
            setCreating(false);
            navigate(feedPath(id));
          }}
        />
      </Show>
    </Page>
  );
}
