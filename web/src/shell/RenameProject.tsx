import { createSignal } from "solid-js";
import { type Project, api } from "../api";
import { Dialog } from "../ui/Dialog";
import { createSubmit } from "../ui/submit";

/** Renames a project. The Projects list and the project switcher both open it; `onDone` refreshes their lists. */
export function RenameProject(props: {
  ws: string;
  project: Project;
  /** Awaited, so the dialog says "Saving..." until the lists show the new name. */
  onDone: () => void | Promise<void>;
  onCancel: () => void;
}) {
  const [name, setName] = createSignal(props.project.name);
  const submit = createSubmit("Saving...", async () => {
    await api.renameProject(props.ws, props.project.id, name().trim());
    await props.onDone();
  });
  return (
    <Dialog
      title="Rename project"
      primary="Save"
      working={submit.working() ?? ""}
      error={submit.error() ?? ""}
      disabled={!name().trim() || name().trim() === props.project.name}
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
    </Dialog>
  );
}
