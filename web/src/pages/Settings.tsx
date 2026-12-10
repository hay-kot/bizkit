import { Match, Show, Switch } from "solid-js";
import { replaceTab } from "./settings/tabs";
import { SETTINGS_TABS, type SettingsTab, settingsTab } from "./settings/tabsModel";
import { roleIn } from "../session";
import { here } from "../shell/where";
import { EmptyState } from "../ui/EmptyState";
import { SettingsIcon } from "../ui/icons";
import { Page } from "../ui/Page";
import { Tabs } from "../ui/Tabs";
import { location } from "../router";
import Features from "./settings/Features";
import General from "./settings/General";
import Invites from "./settings/Invites";
import Members from "./settings/Members";
import Tokens from "./settings/Tokens";

export default function Settings() {
  const ws = () => here().ws ?? "";
  const tab = () => settingsTab(location().query.get("tab"));
  return (
    <Show
      when={roleIn(ws()) === "admin"}
      fallback={
        <Page title="Settings">
          <EmptyState title="Only admins can open settings">
            Ask an admin of this workspace to change members, invites, API tokens or features.
          </EmptyState>
        </Page>
      }
    >
      <Page
        icon={SettingsIcon}
        title="Settings"
        lede="Manage this workspace's name, people, access and features."
      >
        <Tabs<SettingsTab>
          label="Settings sections"
          items={SETTINGS_TABS}
          value={tab()}
          onChange={replaceTab}
        />
        <div role="tabpanel" aria-label={SETTINGS_TABS.find((t) => t.id === tab())?.label}>
          <Switch>
            <Match when={tab() === "general"}>
              <General ws={ws()} />
            </Match>
            <Match when={tab() === "members"}>
              <Members ws={ws()} />
            </Match>
            <Match when={tab() === "invites"}>
              <Invites ws={ws()} />
            </Match>
            <Match when={tab() === "tokens"}>
              <Tokens ws={ws()} />
            </Match>
            <Match when={tab() === "features"}>
              <Features ws={ws()} />
            </Match>
          </Switch>
        </div>
      </Page>
    </Show>
  );
}
