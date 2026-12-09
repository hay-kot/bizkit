import { For, Show, createSignal } from "solid-js";
import { api } from "../api";
import { createLoad } from "../load";
import { follow, navigate } from "../router";
import { Dialog } from "../ui/Dialog";
import { EmptyState } from "../ui/EmptyState";
import { useCreateIntent } from "../ui/intent";
import { Page } from "../ui/Page";
import { Skeleton } from "../ui/Skeleton";
import { Table } from "../ui/Table";
import { CreateScript } from "./scripts/CreateScript";
import { scriptIds } from "./scripts/ids";
import { groupByHook, kindWords } from "./scripts/model";
import { projectScripts } from "./scripts/owners";

const enc = encodeURIComponent;

export default function Scripts() {
  const loaded = createLoad(
    () => {
      const at = scriptIds();
      return at ? `${at.ws}/${at.p}` : undefined;
    },
    async () => {
      const at = scriptIds();
      if (!at) return { hooks: [], scripts: [], owners: new Map<string, string>() };
      const hooks = (await api.hooks(at.ws, at.p)).items;
      const owned = await projectScripts(at.ws, at.p, hooks);
      const owners = new Map(owned.map((o) => [o.script.id, o.owner]));
      return { hooks, scripts: owned.map((o) => o.script), owners };
    },
  );
  const [creating, setCreating] = createSignal(false);
  useCreateIntent(() => setCreating(true));

  const groups = () => {
    const data = loaded.data();
    return data ? groupByHook(data.scripts, data.hooks) : undefined;
  };
  const scriptPath = (id: string) => {
    const at = scriptIds();
    return at ? `/w/${enc(at.ws)}/p/${enc(at.p)}/scripts/${enc(id)}` : "#";
  };

  const newButton = (
    <button type="button" class="primary" onClick={() => setCreating(true)}>
      New script
    </button>
  );

  return (
    <Page
      title="Scripts"
      lede="Scripts are small JavaScript functions that run when something happens in this project. Each one belongs to a hook point."
      actions={newButton}
    >
      <Show when={loaded.error()}>
        <p class="error" role="alert">
          {loaded.error()}
        </p>
      </Show>
      <Show when={!loaded.error()}>
        <Show when={groups()} fallback={<Skeleton lines={4} />}>
          {(list) => (
            <Show
              when={list().length > 0}
              fallback={
                <EmptyState title="No scripts yet" action={newButton}>
                  Pick a hook point and start from a template. A script can post to a webhook, check
                  a request or log what it sees.
                </EmptyState>
              }
            >
              <For each={list()}>
                {(group) => (
                  <div class="block">
                    <div class="hook-head">
                      <h2>{group.id}</h2>
                      <Show when={group.hook}>
                        {(hook) => (
                          <p>
                            {hook().summary} {kindWords(hook())}.
                          </p>
                        )}
                      </Show>
                    </div>
                    <Table
                      label={`Scripts on ${group.id}`}
                      rows={group.scripts}
                      columns={[
                        {
                          key: "name",
                          label: "Name",
                          width: "minmax(0, 3fr)",
                          cell: (s) => (
                            <a href={scriptPath(s.id)} onClick={(e) => follow(e, scriptPath(s.id))}>
                              {s.name}
                            </a>
                          ),
                        },
                        {
                          key: "owner",
                          label: "Belongs to",
                          width: "minmax(0, 2fr)",
                          cell: (s) => loaded.data()?.owners.get(s.id) ?? s.target_id,
                        },
                        {
                          key: "state",
                          label: "State",
                          width: "110px",
                          end: true,
                          cell: (s) => (
                            <span class={{ chip: true, "chip-amber": s.enabled }}>
                              {s.enabled ? "Enabled" : "Disabled"}
                            </span>
                          ),
                        },
                      ]}
                    />
                  </div>
                )}
              </For>
            </Show>
          )}
        </Show>
      </Show>
      <Show when={creating() && loaded.data()}>
        {(data) => (
          <Show
            when={data().hooks.length > 0}
            fallback={
              <Dialog title="New script" onCancel={() => setCreating(false)}>
                <p>This server has no hook points to run scripts on.</p>
              </Dialog>
            }
          >
            <CreateScript
              ws={scriptIds()?.ws ?? ""}
              p={scriptIds()?.p ?? ""}
              hooks={data().hooks}
              onCancel={() => setCreating(false)}
              onDone={(id) => {
                setCreating(false);
                const to = scriptPath(id);
                navigate(to);
              }}
            />
          </Show>
        )}
      </Show>
    </Page>
  );
}
