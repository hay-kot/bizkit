import { Show, createSignal } from "solid-js";
import { type Form, api } from "../../api";
import { Switch } from "../../ui/Switch";
import { act, createSubmit } from "../../ui/submit";
import { validRedirect } from "./model";

/** Name, redirect, on/off and delete. */
export function FormSettings(props: {
  ws: string;
  p: string;
  form: Form;
  onSaved: () => void;
  onDeleted: () => void;
}) {
  const [name, setName] = createSignal(props.form.name);
  const [redirect, setRedirect] = createSignal(props.form.redirect_url ?? "");
  const [enabled, setEnabled] = createSignal(props.form.enabled);

  const dirty = () =>
    name() !== props.form.name ||
    redirect().trim() !== (props.form.redirect_url ?? "") ||
    enabled() !== props.form.enabled;
  const valid = () => name().trim().length > 0 && validRedirect(redirect());

  const save = createSubmit("Saving...", async () => {
    await api.updateForm(props.ws, props.p, props.form.id, {
      name: name().trim(),
      redirect_url: redirect().trim(),
      enabled: enabled(),
    });
    props.onSaved();
  });

  const remove = async () => {
    const done = await act({
      confirm: {
        title: "Delete form",
        body: `${props.form.name} and its submissions will be deleted. Pages that post to it get a 404. This can't be undone.`,
        action: "Delete form",
        danger: true,
      },
      failed: "Couldn't delete the form",
      success: `Deleted ${props.form.name}`,
      run: () => api.deleteForm(props.ws, props.p, props.form.id),
    });
    if (done) props.onDeleted();
  };

  return (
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
          <span>redirect URL</span>
          <input
            type="url"
            autocomplete="off"
            placeholder="https://example.com/thanks"
            value={redirect()}
            onInput={(e) => setRedirect(e.currentTarget.value)}
          />
          <p class="field-hint">Where a browser goes after a post. Empty shows a thank-you page.</p>
        </label>
        <Switch label="Enabled" checked={enabled()} onChange={setEnabled} />
        <Show when={save.error()}>
          <p class="error" role="alert">
            {save.error()}
          </p>
        </Show>
        <div class="row">
          <button
            type="button"
            class="primary"
            disabled={!dirty() || !valid() || !!save.working()}
            onClick={() => void save.run()}
          >
            {save.working() ?? "Save"}
          </button>
          <button type="button" class="danger" onClick={() => void remove()}>
            Delete form
          </button>
        </div>
      </div>
    </div>
  );
}
