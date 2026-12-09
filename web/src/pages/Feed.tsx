import { Match, Show, Switch, createSignal } from "solid-js";
import { createLoad } from "../load";
import { follow, navigate } from "../router";
import { EmptyState } from "../ui/EmptyState";
import { Page } from "../ui/Page";
import { Skeleton } from "../ui/Skeleton";
import { Tabs } from "../ui/Tabs";
import { feedsApi } from "./feeds/api";
import { Consume } from "./feeds/Consume";
import { Events } from "./feeds/Events";
import { FeedSettings } from "./feeds/FeedSettings";
import { feedIds } from "./feeds/ids";
import { Setup } from "./feeds/Setup";
import "../styles/feeds.css";

const enc = encodeURIComponent;

const TABS = [
  { id: "events", label: "Events" },
  { id: "setup", label: "Setup" },
  { id: "consume", label: "Consume" },
  { id: "settings", label: "Settings" },
] as const;
type Tab = (typeof TABS)[number]["id"];

export default function FeedPage() {
  const at = () => {
    const ids = feedIds();
    return ids?.id ? { ws: ids.ws, p: ids.p, id: ids.id } : undefined;
  };
  const loaded = createLoad(
    () => {
      const ids = at();
      return ids ? `${ids.ws}/${ids.p}/${ids.id}` : undefined;
    },
    async () => {
      const ids = at();
      if (!ids) throw new Error("No feed in the address.");
      return feedsApi.get(ids.ws, ids.p, ids.id);
    },
  );
  const listPath = () => {
    const ids = at();
    return ids ? `/w/${enc(ids.ws)}/p/${enc(ids.p)}/feeds` : "/";
  };
  const [tab, setTab] = createSignal<Tab>("events");

  return (
    <Show
      when={!loaded.error()}
      fallback={
        <Page title="Feed">
          <EmptyState
            title="This feed can't be shown"
            action={
              <a class="primary with-mark" href={listPath()} onClick={(e) => follow(e, listPath())}>
                Back to feeds
              </a>
            }
          >
            {loaded.error()}
          </EmptyState>
        </Page>
      }
    >
      <Show
        when={loaded.data()}
        fallback={
          <Page title="Feed">
            <Skeleton lines={6} />
          </Page>
        }
      >
        {(feed) => (
          <Page
            title={feed().name}
            lede={feed().enabled ? undefined : "This feed is disabled. Its URL answers 404."}
          >
            <Tabs<Tab> label="Feed sections" items={[...TABS]} value={tab()} onChange={setTab} />
            <div role="tabpanel" aria-label={TABS.find((t) => t.id === tab())?.label}>
              <Switch>
                <Match when={tab() === "events"}>
                  <Events ws={at()?.ws ?? ""} p={at()?.p ?? ""} id={feed().id} />
                </Match>
                <Match when={tab() === "setup"}>
                  <Setup feed={feed()} />
                </Match>
                <Match when={tab() === "consume"}>
                  <Consume ws={at()?.ws ?? ""} feedId={feed().id} />
                </Match>
                <Match when={tab() === "settings"}>
                  <FeedSettings
                    ws={at()?.ws ?? ""}
                    p={at()?.p ?? ""}
                    feed={feed()}
                    onSaved={() => loaded.reload()}
                    onDeleted={() => navigate(listPath())}
                  />
                </Match>
              </Switch>
            </div>
          </Page>
        )}
      </Show>
    </Show>
  );
}
