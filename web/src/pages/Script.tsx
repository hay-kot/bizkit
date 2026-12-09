import { Show, createSignal } from "solid-js";
import { type HookInfo, type Script as ScriptData, api } from "../api";
import { createLoad } from "../load";
import { follow, navigate } from "../router";
import { EmptyState } from "../ui/EmptyState";
import { Page } from "../ui/Page";
import { Skeleton } from "../ui/Skeleton";
import { Switch } from "../ui/Switch";
import { act, createSubmit } from "../ui/submit";
import { scriptIds } from "./scripts/ids";
import { kindWords } from "./scripts/model";
import { Runs } from "./scripts/Runs";

const enc = encodeURIComponent;

export default function ScriptPage() {
  const at = () => {
    const ids = scriptIds();
    return ids?.id ? { ws: ids.ws, p: ids.p, id: ids.id } : undefined;
  };
  const loaded = createLoad(
    () => {
      const ids = at();
      return ids ? `${ids.ws}/${ids.p}/${ids.id}` : undefined;
    },
    async () => {
      const ids = at();
      if (!ids) throw new Error("No script in the address.");
      const [script, hooks] = await Promise.all([
        api.script(ids.ws, ids.p, ids.id),
        api.hooks(ids.ws, ids.p),
      ]);
      return { script, hook: hooks.items.find((h) => h.id === script.hook) };
    },
  );
  const listPath = () => {
    const ids = at();
    return ids ? `/w/${enc(ids.ws)}/p/${enc(ids.p)}/scripts` : "/";
  };

  return (
    <Show
      when={!loaded.error()}
      fallback={
        <Page title="Script">
          <EmptyState
            title="This script can't be shown"
            action={
              <a class="primary with-mark" href={listPath()} onClick={(e) => follow(e, listPath())}>
                Back to scripts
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
          <Page title="Script">
            <Skeleton lines={6} />
          </Page>
        }
      >
        {(data) => (
          <Editor
            ws={at()?.ws ?? ""}
            p={at()?.p ?? ""}
            script={data().script}
            hook={data().hook}
            listPath={listPath()}
            onSaved={() => loaded.reload()}
          />
        )}
      </Show>
    </Show>
  );
}

function Editor(props: {
  ws: string;
  p: string;
  script: ScriptData;
  hook: HookInfo | undefined;
  listPath: string;
  onSaved: () => void;
}) {
  const start = props.script;
  const [name, setName] = createSignal(start.name);
  const [source, setSource] = createSignal(start.source);
  const [enabled, setEnabled] = createSignal(start.enabled);

  const dirty = () =>
    name() !== props.script.name ||
    source() !== props.script.source ||
    enabled() !== props.script.enabled;
  const valid = () => name().trim().length > 0;

  const save = createSubmit("Saving...", async () => {
    await api.updateScript(props.ws, props.p, props.script.id, {
      name: name().trim(),
      source: source(),
      enabled: enabled(),
    });
    props.onSaved();
  });

  const remove = async () => {
    const done = await act({
      confirm: {
        title: "Delete script",
        body: `${props.script.name} and its runs will be deleted. This can't be undone.`,
        action: "Delete script",
        danger: true,
      },
      failed: "Couldn't delete the script",
      success: `Deleted ${props.script.name}`,
      run: () => api.deleteScript(props.ws, props.p, props.script.id),
    });
    if (done) navigate(props.listPath);
  };

  return (
    <Page
      title={props.script.name}
      lede={props.hook ? `${props.hook.summary} ${kindWords(props.hook)}.` : undefined}
      actions={
        <>
          <button type="button" class="danger" onClick={() => void remove()}>
            Delete script
          </button>
          <button
            type="button"
            class="primary"
            disabled={!dirty() || !valid() || !!save.working()}
            onClick={() => void save.run()}
          >
            {save.working() ?? "Save"}
          </button>
        </>
      }
    >
      <div class="block">
        <div class="stack">
          <label class="field">
            <span>name</span>
            <input
              maxlength="120"
              autocomplete="off"
              value={name()}
              onInput={(e) => setName(e.currentTarget.value)}
            />
          </label>
          <label class="field">
            <span>hook point</span>
            <input value={props.script.hook} disabled />
          </label>
          <Switch label="Enabled" checked={enabled()} onChange={setEnabled} />
          <label class="field">
            <span>belongs to</span>
            <input value={`${props.script.target_kind} ${props.script.target_id}`} disabled />
          </label>
          <label class="field">
            <span>source</span>
            <textarea
              class="code-input"
              aria-label="Source"
              spellcheck={false}
              autocomplete="off"
              value={source()}
              onInput={(e) => setSource(e.currentTarget.value)}
            />
          </label>
          <Show when={save.error()}>
            <p class="error" role="alert">
              {save.error()}
            </p>
          </Show>
        </div>
      </div>
      <Runs ws={props.ws} p={props.p} id={props.script.id} />
    </Page>
  );
}
