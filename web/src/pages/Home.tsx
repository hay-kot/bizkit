import { Show, createSignal } from "solid-js";
import { type MyWorkspace, api } from "../api";
import { formatDate, roleWords } from "../format";
import { follow, navigate } from "../router";
import { forgetWorkspace, loadWorkspaces, workspaceList } from "../session";
import { Dialog } from "../ui/Dialog";
import { EmptyState } from "../ui/EmptyState";
import { useCreateIntent } from "../ui/intent";
import { Page } from "../ui/Page";
import { act, createSubmit } from "../ui/submit";
import { Table } from "../ui/Table";

export default function Home() {
  const [creating, setCreating] = createSignal(false);
  useCreateIntent(() => setCreating(true));

  const leave = (workspace: MyWorkspace) =>
    act({
      confirm: {
        title: "Leave workspace",
        body: `You will lose access to ${workspace.name} until someone invites you again.`,
        action: "Leave workspace",
        danger: true,
      },
      failed: "Couldn't leave the workspace",
      success: `Left ${workspace.name}`,
      run: async () => {
        await api.leaveWorkspace(workspace.id);
        forgetWorkspace(workspace.id);
        await loadWorkspaces();
      },
    });

  return (
    <Page
      title="Workspaces"
      lede="A workspace holds projects, members and API tokens."
      actions={
        <button type="button" class="primary" onClick={() => setCreating(true)}>
          New workspace
        </button>
      }
    >
      <Table
        label="Your workspaces"
        rows={workspaceList()}
        empty={
          <EmptyState
            title="You have no workspaces yet"
            action={
              <button type="button" class="primary" onClick={() => setCreating(true)}>
                New workspace
              </button>
            }
          >
            Create one, or open an invite link from an admin.
          </EmptyState>
        }
        columns={[
          {
            key: "name",
            label: "Name",
            width: "minmax(0, 3fr)",
            cell: (w) => (
              <a
                href={`/w/${encodeURIComponent(w.id)}/projects`}
                onClick={(e) => follow(e, `/w/${encodeURIComponent(w.id)}/projects`)}
              >
                {w.name}
              </a>
            ),
          },
          { key: "role", label: "Your role", width: "110px", cell: (w) => roleWords(w.role) },
          {
            key: "created",
            label: "Created",
            width: "130px",
            cell: (w) => formatDate(w.created_at),
          },
          {
            key: "actions",
            label: "Actions",
            actions: true,
            width: "110px",
            end: true,
            cell: (w) => (
              <button
                type="button"
                class="quiet"
                aria-label={`Leave ${w.name}`}
                onClick={() => void leave(w)}
              >
                Leave
              </button>
            ),
          },
        ]}
      />
      <Show when={creating()}>
        <NewWorkspace onClose={() => setCreating(false)} />
      </Show>
    </Page>
  );
}

function NewWorkspace(props: { onClose: () => void }) {
  const [name, setName] = createSignal("");
  const submit = createSubmit("Creating...", async () => {
    const created = await api.createWorkspace(name().trim());
    await loadWorkspaces();
    props.onClose();
    navigate(`/w/${encodeURIComponent(created.id)}/projects`);
  });
  return (
    <Dialog
      title="New workspace"
      primary="Create workspace"
      working={submit.working() ?? ""}
      error={submit.error() ?? ""}
      disabled={!name().trim()}
      onPrimary={() => void submit.run()}
      onCancel={props.onClose}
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
