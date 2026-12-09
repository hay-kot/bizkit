import { Show, createSignal } from "solid-js";
import { type HookInfo, api } from "../../api";
import { Dialog } from "../../ui/Dialog";
import { Select } from "../../ui/Select";
import { createSubmit } from "../../ui/submit";
import { kindWords, targetsBody, templatesFor, validTargets } from "./model";
import { Targets } from "./Targets";

/** What the dialog starts with, for a button that already knows what the script is for. */
export type ScriptDefaults = {
  hook: string;
  name: string;
  template: string;
  /** The entities the script runs for; left out, every one. */
  targets?: string[];
};

/**
 * The create dialog: a hook point, a name, a starting source and, when the point has them, targets. `defaults`
 * opens it filled in.
 */
export function CreateScript(props: {
  ws: string;
  p: string;
  hooks: HookInfo[];
  defaults?: ScriptDefaults;
  onDone: (id: string) => void;
  onCancel: () => void;
}) {
  const first = props.hooks.find((h) => h.id === props.defaults?.hook) ?? props.hooks[0];
  const [hookId, setHookId] = createSignal(first?.id ?? "");
  const hook = () => props.hooks.find((h) => h.id === hookId());
  const templates = () => {
    const h = hook();
    return h ? templatesFor(h) : [];
  };
  const startTemplates = first ? templatesFor(first) : [];
  const start = startTemplates.find((t) => t.id === props.defaults?.template) ?? startTemplates[0];
  const [templateId, setTemplateId] = createSignal(start?.id ?? "minimal");
  const [name, setName] = createSignal(props.defaults?.name ?? "");
  const [source, setSource] = createSignal(start?.source ?? "");
  const [every, setEvery] = createSignal(!props.defaults?.targets);
  const [picked, setPicked] = createSignal<string[]>(props.defaults?.targets ?? []);

  const useTemplate = (id: string) => {
    setTemplateId(id);
    setSource(templates().find((t) => t.id === id)?.source ?? "");
  };
  const pickHook = (id: string) => {
    setHookId(id);
    setEvery(true);
    setPicked([]);
    useTemplate("minimal");
  };

  const submit = createSubmit("Creating...", async () => {
    const h = hook();
    if (!h) return;
    const created = await api.createScript(props.ws, props.p, {
      hook: h.id,
      name: name().trim(),
      source: source(),
      ...(h.target ? { targets: targetsBody(every(), picked()) } : {}),
    });
    props.onDone(created.id);
  });

  const valid = () =>
    !!hook() &&
    name().trim().length > 0 &&
    source().trim().length > 0 &&
    (!hook()?.target || validTargets(every(), picked()));

  return (
    <Dialog
      title="New script"
      primary="Create script"
      working={submit.working() ?? ""}
      error={submit.error() ?? ""}
      disabled={!valid()}
      onPrimary={() => void submit.run()}
      onCancel={props.onCancel}
    >
      <label class="field">
        <span>hook point</span>
        <Select
          label="Hook point"
          value={hookId()}
          options={props.hooks.map((h) => ({ value: h.id, label: h.id }))}
          onChange={pickHook}
        />
        <Show when={hook()}>
          {(h) => (
            <p class="field-hint">
              {h().summary} {kindWords(h())}.
            </p>
          )}
        </Show>
      </label>
      <label class="field">
        <span>name</span>
        <input
          autofocus
          maxlength="120"
          autocomplete="off"
          value={name()}
          onInput={(e) => setName(e.currentTarget.value)}
        />
      </label>
      <Show when={hook()?.target}>
        {(kind) => (
          <Targets
            ws={props.ws}
            p={props.p}
            kind={kind()}
            every={every()}
            picked={picked()}
            onEvery={setEvery}
            onPicked={setPicked}
          />
        )}
      </Show>
      <Show when={templates().length > 1}>
        <label class="field">
          <span>template</span>
          <Select
            label="Template"
            value={templateId()}
            options={templates().map((t) => ({ value: t.id, label: t.label }))}
            onChange={useTemplate}
          />
        </label>
      </Show>
      <label class="field">
        <span>source</span>
        <textarea
          class="code-input is-short"
          aria-label="Source"
          spellcheck={false}
          autocomplete="off"
          value={source()}
          onInput={(e) => setSource(e.currentTarget.value)}
        />
      </label>
    </Dialog>
  );
}
