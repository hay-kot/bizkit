import { Show, createSignal } from "solid-js";
import { type HookInfo, type Script, api } from "../api";
import { createLoad } from "../load";
import { feedsApi } from "./feeds/api";
import { follow, location, navigate } from "../router";
import { EmptyState } from "../ui/EmptyState";
import { transition } from "../ui/motion";
import { Page } from "../ui/Page";
import { Select } from "../ui/Select";
import { PageSkeleton } from "../ui/Skeleton";
import { Switch } from "../ui/Switch";
import { act, createSubmit } from "../ui/submit";
import { type EditorAt, scriptIds } from "./scripts/ids";
import {
  OWNER_KINDS,
  editorPath,
  kindWords,
  scriptsTabPath,
  startName,
  templatesFor,
} from "./scripts/model";
import { CodeEditor } from "./scripts/CodeEditor";
import { ApiReference } from "./scripts/ApiReference";
import { Runs } from "./scripts/Runs";
import { Tests } from "./scripts/Tests";
import { type DraftCase, fromSaved, sameCases, toSavedList } from "./scripts/testCases";

async function itemName(at: EditorAt): Promise<string> {
  if (at.kind === "forms.form") return (await api.form(at.ws, at.p, at.id)).name;
  return (await feedsApi.get(at.ws, at.p, at.id)).name;
}

export default function ScriptEditorPage() {
  const loaded = createLoad(
    () => {
      const at = scriptIds();
      return at ? `${at.ws}/${at.p}/${at.kind}/${at.id}/${at.hook}` : undefined;
    },
    async () => {
      const at = scriptIds();
      if (!at) throw new Error("No script in the address.");
      const [name, hooks, scripts] = await Promise.all([
        itemName(at),
        api.hooks(at.ws, at.p, at.kind),
        api.scripts(at.ws, at.p, at.kind, at.id),
      ]);
      const hook = hooks.items.find((h) => h.id === at.hook);
      if (!hook) throw new Error(`This ${OWNER_KINDS[at.kind].noun} has no hook point ${at.hook}.`);
      const summary = scripts.items.find((s) => s.hook === at.hook);
      const script = summary ? await api.script(at.ws, at.p, summary.id) : undefined;
      const saved = script ? (await api.tests(at.ws, at.p, script.id)).items : [];
      return { name, hook, script, cases: saved.map(fromSaved) };
    },
  );
  const back = () => {
    const at = scriptIds();
    return at ? scriptsTabPath(at.kind, at) : "/";
  };

  return (
    <Show
      when={!loaded.error()}
      fallback={
        <Page title="Script">
          <EmptyState
            title="This script can't be shown"
            action={
              <a class="primary with-mark" href={back()} onClick={(e) => follow(e, back())}>
                Back to scripts
              </a>
            }
          >
            {loaded.error()}
          </EmptyState>
        </Page>
      }
    >
      <Show when={loaded.data()} fallback={<PageSkeleton />}>
        {(data) => (
          <Show when={scriptIds()}>
            {(at) => (
              <Editor
                at={at()}
                itemName={data().name}
                hook={data().hook}
                script={data().script}
                savedCases={data().cases}
                back={back()}
                onChanged={() => loaded.reload()}
              />
            )}
          </Show>
        )}
      </Show>
    </Show>
  );
}

/** The script of one item on one hook point: a form to make it when missing, to change it when present. */
function Editor(props: {
  at: EditorAt;
  itemName: string;
  hook: HookInfo;
  script: Script | undefined;
  savedCases: DraftCase[];
  back: string;
  onChanged: () => void;
}) {
  const templates = templatesFor(props.hook);
  const wanted = props.script ? undefined : location().query.get("template");
  const start = templates.find((t) => t.id === wanted) ?? templates[0];
  const [templateId, setTemplateId] = createSignal(start?.id ?? "minimal");
  const [name, setName] = createSignal(
    props.script?.name ?? (start ? startName(props.hook, start) : ""),
  );
  const [source, setSource] = createSignal(props.script?.source ?? start?.source ?? "");
  const [enabled, setEnabled] = createSignal(props.script?.enabled ?? true);
  const [cases, setCases] = createSignal(props.savedCases);
  const [showReference, setShowReference] = createSignal(false);

  const useTemplate = (id: string) => {
    const template = templates.find((t) => t.id === id);
    if (!template) return;
    setTemplateId(id);
    setSource(template.source);
    setName(startName(props.hook, template));
  };

  const dirty = () =>
    !props.script ||
    name() !== props.script.name ||
    source() !== props.script.source ||
    enabled() !== props.script.enabled ||
    !sameCases(cases(), props.savedCases);
  const valid = () =>
    name().trim().length > 0 && source().trim().length > 0 && "cases" in toSavedList(cases());

  const save = createSubmit("Saving...", async () => {
    const { ws, p } = props.at;
    const list = toSavedList(cases());
    if ("error" in list) throw new Error(list.error);
    const putCases = async (scriptId: string) => {
      await api.putTests(ws, p, scriptId, list.cases);
      // Show the cases as the server returns them, so the editor is clean again.
      const keys = cases().map((c) => c.key);
      setCases(list.cases.map((c, i) => ({ ...fromSaved(c), key: keys[i] ?? fromSaved(c).key })));
    };
    if (props.script) {
      await api.updateScript(ws, p, props.script.id, {
        name: name().trim(),
        source: source(),
        enabled: enabled(),
      });
      if (!sameCases(cases(), props.savedCases)) await putCases(props.script.id);
      props.onChanged();
      return;
    }
    const created = await api.createScript(ws, p, {
      target_kind: props.at.kind,
      target_id: props.at.id,
      hook: props.at.hook,
      name: name().trim(),
      source: source(),
      enabled: enabled(),
    });
    // The script exists from here on, so a failed cases call still reloads: the drafts stay in the editor,
    // Save turns into an update, and the error shows.
    let failure: unknown;
    if (list.cases.length > 0) {
      try {
        await putCases(created.id);
      } catch (error) {
        failure = error;
      }
    }
    navigate(editorPath(props.at.kind, props.at, props.at.hook), { replace: true });
    props.onChanged();
    if (failure) {
      throw new Error(
        `The script was created, but its test cases were not saved: ${failure instanceof Error ? failure.message : String(failure)}`,
      );
    }
  });

  const remove = async () => {
    const script = props.script;
    if (!script) return;
    const done = await act({
      confirm: {
        title: "Delete script",
        body: `${script.name} and its runs will be deleted. This can't be undone.`,
        action: "Delete script",
        danger: true,
      },
      failed: "Couldn't delete the script",
      success: `Deleted ${script.name}`,
      run: () => api.deleteScript(props.at.ws, props.at.p, script.id),
    });
    if (done) navigate(props.back);
  };

  const noun = () => OWNER_KINDS[props.at.kind].noun;

  return (
    <Page
      title={props.itemName}
      lede={`${props.hook.summary} ${kindWords(props.hook)}.`}
      actions={
        <>
          <button
            type="button"
            aria-expanded={showReference() ? "true" : "false"}
            onClick={() => transition("panel", () => setShowReference(!showReference()))}
          >
            API reference
          </button>
          <Show when={props.script}>
            <button type="button" class="danger" onClick={() => void remove()}>
              Delete script
            </button>
          </Show>
          <button
            type="button"
            class="primary"
            disabled={!dirty() || !valid() || !!save.working()}
            onClick={() => void save.run()}
          >
            {save.working() ?? (props.script ? "Save" : "Create script")}
          </button>
        </>
      }
    >
      <nav aria-label="Breadcrumb">
        <a href={props.back} onClick={(e) => follow(e, props.back)}>
          Back to {props.itemName} scripts
        </a>
      </nav>
      <div class="with-panel">
        <div class="panel-main">
          <div class="block">
            <h2>{props.hook.id}</h2>
            <div class="stack">
              <Show when={!props.script && templates.length > 1}>
                <label class="field">
                  <span>template</span>
                  <Select
                    label="Template"
                    value={templateId()}
                    options={templates.map((t) => ({ value: t.id, label: t.label }))}
                    onChange={useTemplate}
                  />
                </label>
              </Show>
              <label class="field">
                <span>name</span>
                <input
                  maxlength="120"
                  autocomplete="off"
                  value={name()}
                  onInput={(e) => setName(e.currentTarget.value)}
                />
              </label>
              <Switch label="Enabled" checked={enabled()} onChange={setEnabled} />
              <label class="field">
                <span>source</span>
                <CodeEditor label="Source" value={source()} onInput={setSource} />
              </label>
              <Show when={save.error()}>
                <p class="error" role="alert">
                  {save.error()}
                </p>
              </Show>
              <Show when={!props.script}>
                <p class="field-hint">
                  The script belongs to this {noun()}. Deleting the {noun()} deletes it.
                </p>
              </Show>
            </div>
          </div>
          <Tests
            ws={props.at.ws}
            p={props.at.p}
            scriptId={props.script?.id}
            hook={props.hook}
            source={source()}
            cases={cases()}
            onCases={setCases}
          />
          <Show when={props.script}>
            {(script) => <Runs ws={props.at.ws} p={props.at.p} id={script().id} />}
          </Show>
        </div>
        <Show when={showReference()}>
          <ApiReference
            hook={props.hook}
            onClose={() => transition("panel", () => setShowReference(false))}
          />
        </Show>
      </div>
    </Page>
  );
}
