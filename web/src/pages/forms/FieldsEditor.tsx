import { For, Show, createSignal } from "solid-js";
import { ApiFailure, type FieldKind, type Form, api } from "../../api";
import { Select } from "../../ui/Select";
import { Switch } from "../../ui/Switch";
import {
  type Draft,
  KIND_OPTIONS,
  MAX_FIELDS,
  blankDraft,
  changed,
  moved,
  problemText,
  problemsByField,
  toDrafts,
  toFields,
} from "./fieldModel";

/** The builder for a form's field list: add, edit, reorder and remove, then save. */
export function Fields(props: { ws: string; p: string; form: Form; onSaved: () => void }) {
  const [drafts, setDrafts] = createSignal<Draft[]>(toDrafts(props.form.fields));
  const [problems, setProblems] = createSignal(problemsByField(undefined));
  const [error, setError] = createSignal<string | undefined>(undefined);
  const [saving, setSaving] = createSignal(false);
  let list: HTMLDivElement | undefined;

  const dirty = () => changed(drafts(), props.form.fields);
  const edit = (at: number, change: Partial<Draft>) =>
    setDrafts(drafts().map((draft, i) => (i === at ? { ...draft, ...change } : draft)));
  const add = () => {
    setDrafts([...drafts(), blankDraft()]);
    queueMicrotask(() => {
      const names = list?.querySelectorAll<HTMLInputElement>("[data-name-input]");
      names?.[names.length - 1]?.focus();
    });
  };
  const remove = (at: number) => {
    setProblems(new Map());
    setDrafts(drafts().filter((_, i) => i !== at));
  };
  const move = (at: number, by: -1 | 1) => {
    setProblems(new Map());
    setDrafts(moved(drafts(), at, by));
    const direction = by === -1 ? "up" : "down";
    // The row keeps its place in the DOM and takes the other field's values, so focus follows the field.
    queueMicrotask(() => {
      const row = list?.querySelector(`[data-row="${at + by}"]`);
      const wanted = row?.querySelector<HTMLButtonElement>(`[data-move="${direction}"]`);
      const other = row?.querySelector<HTMLButtonElement>(
        `[data-move]:not([data-move="${direction}"])`,
      );
      (wanted && !wanted.disabled ? wanted : other)?.focus();
    });
  };

  const save = async () => {
    if (saving()) return;
    setSaving(true);
    setError(undefined);
    setProblems(new Map());
    try {
      await api.updateForm(props.ws, props.p, props.form.id, { fields: toFields(drafts()) });
      props.onSaved();
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : String(failure));
      if (failure instanceof ApiFailure) setProblems(problemsByField(failure.fields));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div class="block">
      <div class="stack">
        <div class="stack-tight">
          <h2>Fields</h2>
          <p class="field-hint">
            A form with no fields keeps every field a visitor posts. Once you add fields, the form
            keeps and checks only those: a post that fails a check gets the errors back and is not
            stored.
          </p>
        </div>
        <div class="field-list" ref={(el) => (list = el)}>
          <Show
            when={drafts().length > 0}
            fallback={<p class="notice">No fields yet. This form keeps everything it is sent.</p>}
          >
            <For each={drafts()} keyed={false}>
              {(draft, at) => (
                <FieldRow
                  at={at}
                  count={drafts().length}
                  draft={draft()}
                  problems={(problems().get(at) ?? []).map(problemText)}
                  onChange={(change) => edit(at, change)}
                  onMove={(by) => move(at, by)}
                  onRemove={() => remove(at)}
                />
              )}
            </For>
          </Show>
        </div>
        <Show when={error()}>
          <p class="error" role="alert">
            {error()}
          </p>
        </Show>
        <div class="row">
          <button
            type="button"
            class="quiet field-add"
            disabled={drafts().length >= MAX_FIELDS}
            onClick={add}
          >
            Add field
          </button>
          <button
            type="button"
            class="primary"
            disabled={!dirty() || saving()}
            onClick={() => void save()}
          >
            {saving() ? "Saving..." : "Save fields"}
          </button>
        </div>
      </div>
    </div>
  );
}

function FieldRow(props: {
  at: number;
  count: number;
  draft: Draft;
  problems: string[];
  onChange: (change: Partial<Draft>) => void;
  onMove: (by: -1 | 1) => void;
  onRemove: () => void;
}) {
  const n = () => props.at + 1;
  return (
    <div class="field-card" role="group" aria-label={`Field ${n()}`} data-row={props.at}>
      <div class="field-card-head">
        <h3>Field {n()}</h3>
        <div class="row">
          <button
            type="button"
            class="quiet"
            data-move="up"
            aria-label={`Move field ${n()} up`}
            disabled={props.at === 0}
            onClick={() => props.onMove(-1)}
          >
            Up
          </button>
          <button
            type="button"
            class="quiet"
            data-move="down"
            aria-label={`Move field ${n()} down`}
            disabled={props.at === props.count - 1}
            onClick={() => props.onMove(1)}
          >
            Down
          </button>
          <button
            type="button"
            class="danger"
            aria-label={`Remove field ${n()}`}
            onClick={props.onRemove}
          >
            Remove
          </button>
        </div>
      </div>
      <div class="field-grid">
        <label class="field">
          <span>name</span>
          <input
            data-name-input
            maxlength="64"
            autocomplete="off"
            spellcheck={false}
            placeholder="email"
            value={props.draft.name}
            onInput={(e) => props.onChange({ name: e.currentTarget.value })}
          />
        </label>
        <label class="field">
          <span>label (optional)</span>
          <input
            maxlength="120"
            autocomplete="off"
            placeholder={props.draft.name || "Shown to visitors"}
            value={props.draft.label}
            onInput={(e) => props.onChange({ label: e.currentTarget.value })}
          />
        </label>
        <label class="field">
          <span>type</span>
          <Select
            label={`Type of field ${n()}`}
            value={props.draft.kind}
            options={KIND_OPTIONS}
            onChange={(kind: FieldKind) => props.onChange({ kind })}
          />
        </label>
        <label class="field">
          <span>max length</span>
          <input
            type="number"
            min="1"
            max="10000"
            placeholder="10000"
            value={props.draft.maxLength}
            onInput={(e) => props.onChange({ maxLength: e.currentTarget.value })}
          />
        </label>
      </div>
      <Show when={props.draft.kind === "choice"}>
        <label class="field">
          <span>options, one per line</span>
          <textarea
            class="field-options"
            spellcheck={false}
            autocomplete="off"
            value={props.draft.options}
            onInput={(e) => props.onChange({ options: e.currentTarget.value })}
          />
        </label>
        <Switch
          label="Allow several"
          checked={props.draft.multiple}
          onChange={(multiple) => props.onChange({ multiple })}
        />
      </Show>
      <Switch
        label="Required"
        checked={props.draft.required}
        onChange={(required) => props.onChange({ required })}
      />
      <Show when={props.problems.length > 0}>
        <ul class="field-problems">
          <For each={props.problems}>{(message) => <li class="error">{message}</li>}</For>
        </ul>
      </Show>
    </div>
  );
}
