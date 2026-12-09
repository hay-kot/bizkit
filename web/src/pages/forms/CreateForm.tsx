import { createSignal } from "solid-js";
import { api } from "../../api";
import { Dialog } from "../../ui/Dialog";
import { createSubmit } from "../../ui/submit";
import { validRedirect } from "./model";

/** The create dialog: a name and, if the browser should leave the page after a post, a redirect URL. */
export function CreateForm(props: {
  ws: string;
  p: string;
  onDone: (id: string) => void;
  onCancel: () => void;
}) {
  const [name, setName] = createSignal("");
  const [redirect, setRedirect] = createSignal("");
  const submit = createSubmit("Creating...", async () => {
    const url = redirect().trim();
    const created = await api.createForm(props.ws, props.p, {
      name: name().trim(),
      ...(url ? { redirect_url: url } : {}),
    });
    props.onDone(created.id);
  });
  const valid = () => name().trim().length > 0 && validRedirect(redirect());

  return (
    <Dialog
      title="New form"
      primary="Create form"
      working={submit.working() ?? ""}
      error={submit.error() ?? ""}
      disabled={!valid()}
      onPrimary={() => void submit.run()}
      onCancel={props.onCancel}
    >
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
      <label class="field">
        <span>redirect URL (optional)</span>
        <input
          type="url"
          autocomplete="off"
          placeholder="https://example.com/thanks"
          value={redirect()}
          onInput={(e) => setRedirect(e.currentTarget.value)}
        />
        <p class="field-hint">
          Where a browser goes after a post. Left empty, it sees a thank-you page.
        </p>
      </label>
    </Dialog>
  );
}
