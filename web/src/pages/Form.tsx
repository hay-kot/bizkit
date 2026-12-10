import { For, Match, Show, Switch, createEffect, createMemo } from "solid-js";
import { api } from "../api";
import { createLoad } from "../load";
import { sectionsFor } from "../modules/sections";
import { follow, location, navigate } from "../router";
import { featureOn, roleIn } from "../session";
import { EmptyState } from "../ui/EmptyState";
import {
  EmbedIcon,
  FieldsIcon,
  FormsIcon,
  InboxIcon,
  SettingsIcon,
  moduleIcons,
} from "../ui/icons";
import { Page } from "../ui/Page";
import { SectionHost } from "../ui/SectionHost";
import { PageSkeleton } from "../ui/Skeleton";
import { Tabs } from "../ui/Tabs";
import { Embed } from "./forms/Embed";
import { Fields } from "./forms/FieldsEditor";
import { FormSettings } from "./forms/FormSettings";
import { formIds } from "./forms/ids";
import { pickTab } from "./forms/model";
import { Submissions } from "./forms/Submissions";

const enc = encodeURIComponent;
const FORM_KIND = "forms.form";

export default function FormPage() {
  const at = () => {
    const ids = formIds();
    return ids?.id ? { ws: ids.ws, p: ids.p, id: ids.id } : undefined;
  };
  const loaded = createLoad(
    () => {
      const ids = at();
      return ids ? `${ids.ws}/${ids.p}/${ids.id}` : undefined;
    },
    async () => {
      const ids = at();
      if (!ids) throw new Error("No form in the address.");
      return api.form(ids.ws, ids.p, ids.id);
    },
  );
  const listPath = () => {
    const ids = at();
    return ids ? `/w/${enc(ids.ws)}/p/${enc(ids.p)}/forms` : "/";
  };
  const sections = () => {
    const ws = at()?.ws;
    return sectionsFor(FORM_KIND, {
      featureOn: (name) => featureOn(ws, name),
      admin: roleIn(ws) === "admin",
    });
  };
  const tabs = () => [
    { id: "submissions", label: "Submissions", icon: InboxIcon },
    { id: "fields", label: "Fields", icon: FieldsIcon },
    { id: "settings", label: "Settings", icon: SettingsIcon },
    { id: "embed", label: "Embed", icon: EmbedIcon },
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
  // Submissions arrive while the page is open, so coming back to the list reads the counts on its tabs again.
  createEffect(
    createMemo(tab),
    (id) => {
      if (id === "submissions") loaded.reload();
    },
    { defer: true },
  );
  const showTab = (id: string) => navigate(`${location().path}?tab=${enc(id)}`, { replace: true });

  return (
    <Show
      when={!loaded.error()}
      fallback={
        <Page title="Form">
          <EmptyState
            title="This form can't be shown"
            action={
              <a class="primary with-mark" href={listPath()} onClick={(e) => follow(e, listPath())}>
                Back to forms
              </a>
            }
          >
            {loaded.error()}
          </EmptyState>
        </Page>
      }
    >
      <Show when={loaded.data()} fallback={<PageSkeleton />}>
        {(form) => (
          <Page
            icon={FormsIcon}
            title={form().name}
            lede={
              form().enabled
                ? "Posts to this form are stored as submissions."
                : "This form is off. Posts to it get a 404."
            }
          >
            <Tabs label="Form sections" items={tabs()} value={tab()} onChange={showTab} />
            <div role="tabpanel" aria-label={tabs().find((t) => t.id === tab())?.label}>
              <Switch
                fallback={
                  <For each={sections().filter((s) => s.key === tab())}>
                    {(section) => (
                      <SectionHost
                        section={section}
                        ws={at()?.ws ?? ""}
                        project={at()?.p ?? ""}
                        kind={FORM_KIND}
                        entityId={form().id}
                      />
                    )}
                  </For>
                }
              >
                <Match when={tab() === "submissions"}>
                  <Submissions
                    ws={at()?.ws ?? ""}
                    p={at()?.p ?? ""}
                    form={form()}
                    onChanged={() => loaded.reload()}
                  />
                </Match>
                <Match when={tab() === "fields"}>
                  <Fields
                    ws={at()?.ws ?? ""}
                    p={at()?.p ?? ""}
                    form={form()}
                    onSaved={() => loaded.reload()}
                  />
                </Match>
                <Match when={tab() === "embed"}>
                  <Embed form={form()} />
                </Match>
                <Match when={tab() === "settings"}>
                  <FormSettings
                    ws={at()?.ws ?? ""}
                    p={at()?.p ?? ""}
                    form={form()}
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
