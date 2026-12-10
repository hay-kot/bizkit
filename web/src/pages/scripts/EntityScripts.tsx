import { For, Show } from "solid-js";
import { type ScriptSummary, api } from "../../api";
import type { EntitySectionProps } from "../../modules/types";
import { createLoad } from "../../load";
import { follow } from "../../router";
import { EmptyState } from "../../ui/EmptyState";
import { AddIcon, EditIcon, EmptySlotIcon, OkIcon } from "../../ui/icons";
import { Skeleton } from "../../ui/Skeleton";
import { Switch } from "../../ui/Switch";
import { act } from "../../ui/submit";
import {
  DISCORD_TEMPLATE,
  FORM_SUBMISSION_HOOK,
  type HookCard,
  editorPath,
  hookCards,
  isOwnerKind,
  kindWords,
  lastRunWhen,
  lastRunWords,
} from "./model";

/**
 * The Scripts tab of a form or a feed: one card per hook point of its kind. A card shows the item's
 * script on that point, or offers to add one.
 */
export default function EntityScripts(props: EntitySectionProps) {
  const loaded = createLoad(
    () => `${props.ws}/${props.project}/${props.kind}/${props.entityId}`,
    async () => {
      const [hooks, scripts] = await Promise.all([
        api.hooks(props.ws, props.project, props.kind),
        api.scripts(props.ws, props.project, props.kind, props.entityId),
      ]);
      return hookCards(hooks.items, scripts.items);
    },
  );
  const at = () => ({ ws: props.ws, p: props.project, id: props.entityId });
  const open = (hook: string, template?: string) =>
    isOwnerKind(props.kind) ? editorPath(props.kind, at(), hook, template) : "#";
  const discordFree = () =>
    props.kind === "forms.form" &&
    loaded
      .data()
      ?.some((card) => card.hook.id === FORM_SUBMISSION_HOOK && card.script === undefined);

  const toggle = async (script: ScriptSummary, enabled: boolean) => {
    const done = await act({
      failed: "Couldn't change the script",
      run: () => api.updateScript(props.ws, props.project, script.id, { enabled }),
    });
    if (done) loaded.reload();
  };

  return (
    <div class="block">
      <div class="runs-head">
        <h2>Scripts</h2>
        <Show when={discordFree()}>
          <a
            class="primary"
            href={open(FORM_SUBMISSION_HOOK, DISCORD_TEMPLATE)}
            onClick={(e) => follow(e, open(FORM_SUBMISSION_HOOK, DISCORD_TEMPLATE))}
          >
            Notify on Discord
          </a>
        </Show>
      </div>
      <Show
        when={!loaded.error()}
        fallback={
          <p class="error" role="alert">
            {loaded.error()}
          </p>
        }
      >
        <Show when={loaded.data()} fallback={<Skeleton lines={4} />}>
          {(cards) => (
            <Show
              when={cards().length > 0}
              fallback={
                <EmptyState title="No hook points">Nothing here can run a script.</EmptyState>
              }
            >
              <div class="hook-slots">
                <For each={cards()}>
                  {(card) => (
                    <HookCardView
                      card={card}
                      openPath={open(card.hook.id)}
                      onToggle={(script, enabled) => void toggle(script, enabled)}
                    />
                  )}
                </For>
              </div>
            </Show>
          )}
        </Show>
      </Show>
    </div>
  );
}

/**
 * One hook point, laid out like GitHub's repository webhooks list: an attached script is a bordered row with
 * its name, state, last delivery and actions, and an empty point is a dashed placeholder with a secondary add
 * action, so the attached script is the heaviest thing on the tab.
 */
function HookCardView(props: {
  card: HookCard;
  openPath: string;
  onToggle: (script: ScriptSummary, enabled: boolean) => void;
}) {
  const hook = () => props.card.hook;
  const runFailed = () => !!props.card.lastRun && props.card.lastRun.status !== "ok";
  return (
    <article class="hook-slot" aria-label={hook().id}>
      <div class="hook-head">
        <h3>{hook().id}</h3>
        <p>
          {hook().summary} <span class="hook-kind">{kindWords(hook())}.</span>
        </p>
      </div>
      <Show
        when={props.card.script}
        fallback={
          <div class="hook-empty">
            <span class="hook-empty-text">
              <EmptySlotIcon aria-hidden="true" />
              No script
            </span>
            <a
              class="hook-action"
              href={props.openPath}
              onClick={(e) => follow(e, props.openPath)}
              aria-label={`Add script on ${hook().id}`}
            >
              <AddIcon aria-hidden="true" />
              Add script
            </a>
          </div>
        }
      >
        {(script) => (
          <div class={{ "hook-script": true, "is-off": !script().enabled }}>
            <span
              aria-hidden="true"
              class={{
                "run-dot": true,
                "is-ok": props.card.lastRun?.status === "ok",
                "is-bad": runFailed(),
              }}
            />
            <div class="hook-script-text">
              <strong>{script().name}</strong>
              <span class="hook-script-meta">
                <Show when={!script().enabled}>
                  <span class="chip">Disabled</span>
                </Show>
                <span
                  class={{
                    chip: true,
                    "chip-ok": props.card.lastRun?.status === "ok",
                    "chip-bad": runFailed(),
                  }}
                >
                  <Show when={props.card.lastRun?.status === "ok"}>
                    <OkIcon size={12} aria-hidden="true" />
                  </Show>
                  {lastRunWords(props.card)}
                </span>
                <Show when={lastRunWhen(props.card)}>{(when) => <span>{when()}</span>}</Show>
              </span>
            </div>
            <div class="hook-script-actions">
              <Switch
                label="Enabled"
                checked={script().enabled}
                onChange={(on) => props.onToggle(script(), on)}
              />
              <a
                class="hook-action"
                href={props.openPath}
                onClick={(e) => follow(e, props.openPath)}
              >
                <EditIcon aria-hidden="true" />
                Edit
              </a>
            </div>
          </div>
        )}
      </Show>
    </article>
  );
}
