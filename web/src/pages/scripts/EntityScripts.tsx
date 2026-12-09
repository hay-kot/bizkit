import { For, Show } from "solid-js";
import { type ScriptRunSummary, type ScriptSummary, api } from "../../api";
import type { EntitySectionProps } from "../../modules/types";
import { createLoad } from "../../load";
import { follow } from "../../router";
import { EmptyState } from "../../ui/EmptyState";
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
      const lastRuns = new Map<string, ScriptRunSummary>();
      await Promise.all(
        scripts.items.map(async (script) => {
          const [latest] = (await api.runs(props.ws, props.project, script.id)).items;
          if (latest) lastRuns.set(script.id, latest);
        }),
      );
      return hookCards(hooks.items, scripts.items, lastRuns);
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
              <For each={cards()}>
                {(card) => (
                  <HookCardView
                    card={card}
                    openPath={open(card.hook.id)}
                    onToggle={(script, enabled) => void toggle(script, enabled)}
                  />
                )}
              </For>
            </Show>
          )}
        </Show>
      </Show>
    </div>
  );
}

function HookCardView(props: {
  card: HookCard;
  openPath: string;
  onToggle: (script: ScriptSummary, enabled: boolean) => void;
}) {
  const hook = () => props.card.hook;
  return (
    <article class="block hook-card" aria-label={hook().id}>
      <div class="hook-head">
        <h3>{hook().id}</h3>
        <p>
          {hook().summary} {kindWords(hook())}.
        </p>
      </div>
      <Show
        when={props.card.script}
        fallback={
          <div class="row">
            <span>No script</span>
            <a
              class="primary"
              href={props.openPath}
              onClick={(e) => follow(e, props.openPath)}
              aria-label={`Add script on ${hook().id}`}
            >
              Add script
            </a>
          </div>
        }
      >
        {(script) => (
          <div class="row">
            <strong>{script().name}</strong>
            <Switch
              label="Enabled"
              checked={script().enabled}
              onChange={(on) => props.onToggle(script(), on)}
            />
            <span
              class={{
                chip: true,
                "chip-ok": props.card.lastRun?.status === "ok",
                "chip-bad": !!props.card.lastRun && props.card.lastRun.status !== "ok",
              }}
            >
              {lastRunWords(props.card)}
            </span>
            <a href={props.openPath} onClick={(e) => follow(e, props.openPath)}>
              Edit
            </a>
          </div>
        )}
      </Show>
    </article>
  );
}
