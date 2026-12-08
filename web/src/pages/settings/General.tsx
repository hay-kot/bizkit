import { Show, createSignal } from "solid-js";
import { api } from "../../api";
import { navigate } from "../../router";
import { forgetWorkspace, loadWorkspaces, workspaceName } from "../../session";
import { act, createSubmit } from "../../ui/submit";
import { toast } from "../../ui/toastStore";

export default function General(props: { ws: string }) {
  const [name, setName] = createSignal(workspaceName(props.ws) ?? "");
  const save = createSubmit("Saving...", async () => {
    await api.renameWorkspace(props.ws, name().trim());
    await loadWorkspaces();
    toast("Saved", { tone: "ok" });
  });
  const unchanged = () => !name().trim() || name().trim() === workspaceName(props.ws);

  const remove = () =>
    act({
      confirm: {
        title: "Delete workspace",
        body: `${workspaceName(props.ws) ?? "This workspace"}, its projects, secrets, members and API tokens will be deleted. This can't be undone.`,
        action: "Delete workspace",
        danger: true,
      },
      failed: "Couldn't delete the workspace",
      run: async () => {
        await api.deleteWorkspace(props.ws);
        forgetWorkspace(props.ws);
        await loadWorkspaces();
        navigate("/");
      },
    });

  return (
    <>
      <div class="block">
        <h2>Name</h2>
        <p class="fine">Shown in the workspace switcher and on invite links.</p>
        <form
          class="form row-form"
          onSubmit={(e) => {
            e.preventDefault();
            if (!unchanged()) void save.run();
          }}
        >
          <label class="field">
            <span>workspace name</span>
            <input
              maxlength="120"
              autocomplete="off"
              value={name()}
              onInput={(e) => setName(e.currentTarget.value)}
            />
          </label>
          <button type="submit" class="primary" disabled={unchanged() || !!save.working()}>
            {save.working() ?? "Save"}
          </button>
        </form>
        <Show when={save.error()}>
          {(words) => (
            <p class="error" role="alert">
              {words()}
            </p>
          )}
        </Show>
      </div>
      <div class="block">
        <h2>Delete workspace</h2>
        <p class="fine">Removes the workspace and everything in it for every member.</p>
        <button type="button" class="danger" onClick={() => void remove()}>
          Delete workspace
        </button>
      </div>
    </>
  );
}
