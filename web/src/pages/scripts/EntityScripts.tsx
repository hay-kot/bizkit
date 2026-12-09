import { Show, createSignal } from "solid-js";
import { api } from "../../api";
import type { EntitySectionProps } from "../../modules/types";
import { createLoad } from "../../load";
import { follow } from "../../router";
import { EmptyState } from "../../ui/EmptyState";
import { Table } from "../../ui/Table";
import { CreateScript } from "./CreateScript";
import { EVERY, FORM_SUBMISSION_HOOK, scriptsForEntity } from "./model";

const enc = encodeURIComponent;

/**
 * The scripts that run for one entity (a form): the ones naming it and the ones for every entity of its kind.
 * Offers the Discord notification for the entity's submissions.
 */
export default function EntityScripts(props: EntitySectionProps) {
  const loaded = createLoad(
    () => `${props.ws}/${props.project}/${props.kind}/${props.entityId}`,
    async () => {
      const [hooks, scripts] = await Promise.all([
        api.hooks(props.ws, props.project),
        api.scripts(props.ws, props.project),
      ]);
      return {
        hooks: hooks.items,
        scripts: scriptsForEntity(scripts.items, hooks.items, props.kind, props.entityId),
      };
    },
  );
  const [creating, setCreating] = createSignal(false);
  const scriptPath = (id: string) =>
    `/w/${enc(props.ws)}/p/${enc(props.project)}/scripts/${enc(id)}`;
  const canNotify = () => !!loaded.data()?.hooks.some((h) => h.id === FORM_SUBMISSION_HOOK);

  return (
    <div class="block">
      <div class="runs-head">
        <h2>Scripts</h2>
        <button
          type="button"
          class="primary"
          disabled={!canNotify()}
          onClick={() => setCreating(true)}
        >
          Notify on Discord
        </button>
      </div>
      <Table
        label="Scripts for this form"
        rows={loaded.data()?.scripts}
        error={loaded.error()}
        empty={
          <EmptyState title="No scripts for this form">
            Scripts run when something happens. Notify on Discord posts each new submission to a
            webhook stored as the DISCORD_WEBHOOK_URL secret.
          </EmptyState>
        }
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
          { key: "hook", label: "Hook point", width: "minmax(0, 3fr)", cell: (s) => s.hook },
          {
            key: "runs-for",
            label: "Runs for",
            width: "minmax(0, 2fr)",
            cell: (s) => {
              const noun =
                loaded.data()?.hooks.find((h) => h.id === s.hook)?.target?.noun ?? "item";
              return s.targets.includes(EVERY) ? `Every ${noun}` : `This ${noun}`;
            },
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
      <Show when={creating() && loaded.data()}>
        {(data) => (
          <CreateScript
            ws={props.ws}
            p={props.project}
            hooks={data().hooks}
            defaults={{
              hook: FORM_SUBMISSION_HOOK,
              name: "Notify on Discord",
              template: "discord",
              targets: [props.entityId],
            }}
            onCancel={() => setCreating(false)}
            onDone={() => {
              setCreating(false);
              loaded.reload();
            }}
          />
        )}
      </Show>
    </div>
  );
}
