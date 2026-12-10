import { For, Match, Show, Switch } from "solid-js";
import { createLoad } from "../load";
import { sectionsFor } from "../modules/sections";
import { follow, location, navigate } from "../router";
import { featureOn, roleIn } from "../session";
import { EmptyState } from "../ui/EmptyState";
import {
  ConsumeIcon,
  EventsIcon,
  FeedsIcon,
  RejectionsIcon,
  SettingsIcon,
  SetupIcon,
  moduleIcons,
} from "../ui/icons";
import { Page } from "../ui/Page";
import { SectionHost } from "../ui/SectionHost";
import { PageSkeleton } from "../ui/Skeleton";
import { Tabs } from "../ui/Tabs";
import { feedsApi } from "./feeds/api";
import { Consume } from "./feeds/Consume";
import { Events } from "./feeds/Events";
import { FeedSettings } from "./feeds/FeedSettings";
import { feedIds } from "./feeds/ids";
import { Rejections } from "./feeds/Rejections";
import { pickTab } from "./forms/model";
import { Setup } from "./feeds/Setup";
import "../styles/feeds.css";

const enc = encodeURIComponent;

const TABS = [
  { id: "events", label: "Events", icon: EventsIcon },
  { id: "setup", label: "Setup", icon: SetupIcon },
  { id: "rejections", label: "Rejections", icon: RejectionsIcon },
  { id: "consume", label: "Consume", icon: ConsumeIcon },
  { id: "settings", label: "Settings", icon: SettingsIcon },
] as const;
const FEED_KIND = "feeds.feed";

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
  const sections = () => {
    const ws = at()?.ws;
    return sectionsFor(FEED_KIND, {
      featureOn: (name) => featureOn(ws, name),
      admin: roleIn(ws) === "admin",
    });
  };
  const tabs = () => [
    ...TABS,
    ...sections().map((section) => ({
      id: section.key,
      label: section.label,
      icon: moduleIcons[section.icon],
    })),
  ];
  const tab = () =>
    pickTab(
      location().query.get("tab"),
      tabs().map((t) => t.id),
    );
  const showTab = (id: string) => navigate(`${location().path}?tab=${enc(id)}`, { replace: true });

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
      <Show when={loaded.data()} fallback={<PageSkeleton />}>
        {(feed) => (
          <Page
            icon={FeedsIcon}
            title={feed().name}
            lede={feed().enabled ? undefined : "This feed is disabled. Its URL answers 404."}
          >
            <Tabs label="Feed sections" items={tabs()} value={tab()} onChange={showTab} />
            <div role="tabpanel" aria-label={tabs().find((t) => t.id === tab())?.label}>
              <Switch
                fallback={
                  <For each={sections().filter((s) => s.key === tab())}>
                    {(section) => (
                      <SectionHost
                        section={section}
                        ws={at()?.ws ?? ""}
                        project={at()?.p ?? ""}
                        kind={FEED_KIND}
                        entityId={feed().id}
                      />
                    )}
                  </For>
                }
              >
                <Match when={tab() === "events"}>
                  <Events ws={at()?.ws ?? ""} p={at()?.p ?? ""} id={feed().id} />
                </Match>
                <Match when={tab() === "setup"}>
                  <Setup
                    ws={at()?.ws ?? ""}
                    p={at()?.p ?? ""}
                    feed={feed()}
                    onChanged={() => loaded.reload()}
                  />
                </Match>
                <Match when={tab() === "rejections"}>
                  <Rejections ws={at()?.ws ?? ""} p={at()?.p ?? ""} id={feed().id} />
                </Match>
                <Match when={tab() === "consume"}>
                  <Consume ws={at()?.ws ?? ""} p={at()?.p ?? ""} feedId={feed().id} />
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
