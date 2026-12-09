import { createSignal } from "solid-js";
import { Dialog } from "../../ui/Dialog";
import { createSubmit } from "../../ui/submit";
import { type Draft, draftProblem, suggestedSecrets, verifierInput } from "./draft";
import { feedsApi } from "./api";
import { VerifierFields } from "./VerifierFields";

/** The create dialog: a name and how deliveries are verified. */
export function CreateFeed(props: {
  ws: string;
  p: string;
  secretNames: string[];
  onDone: (id: string) => void;
  onCancel: () => void;
}) {
  const [name, setName] = createSignal("");
  const [draft, setDraft] = createSignal<Draft>({
    choice: "github",
    secrets: suggestedSecrets("github", props.secretNames),
  });

  const submit = createSubmit("Creating...", async () => {
    const created = await feedsApi.create(props.ws, props.p, {
      name: name().trim(),
      verifier: verifierInput(draft()),
    });
    props.onDone(created.id);
  });

  const valid = () => name().trim().length > 0 && draftProblem(draft()) === undefined;

  return (
    <Dialog
      title="New feed"
      primary="Create feed"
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
      <VerifierFields draft={draft()} known={props.secretNames} onChange={setDraft} />
    </Dialog>
  );
}
