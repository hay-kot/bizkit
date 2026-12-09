import { Show, createSignal } from "solid-js";
import { type Project, api } from "../api";
import { formatDate } from "../format";
import { createLoad } from "../load";
import { navFor, navHref } from "../modules";
import { follow } from "../router";
import { loadProjects, roleIn } from "../session";
import { here } from "../shell/where";
import { Dialog } from "../ui/Dialog";
import { EmptyState } from "../ui/EmptyState";
import { useCreateIntent } from "../ui/intent";
import { Page } from "../ui/Page";
import { act, createSubmit } from "../ui/submit";
import { Table } from "../ui/Table";

export default function Projects() {
  const ws = () => here().ws;
  const projects = createLoad(ws, loadProjects);
  const admin = () => roleIn(ws()) === "admin";
  const [creating, setCreating] = createSignal(false);
  const [renaming, setRenaming] = createSignal<Project | undefined>(undefined);
  useCreateIntent(() => setCreating(true));

  const open = (project: Project) => {
    const first = navFor("project")[0];
    return (first && navHref(first, { ws: ws() ?? "", p: project.id })) ?? "#";
  };

  const remove = (project: Project) =>
    act({
      confirm: {
        title: "Delete project",
        body: `${project.name} and everything in it, its secrets included, will be deleted. This can't be undone.`,
        action: "Delete project",
        danger: true,
      },
      failed: "Couldn't delete the project",
      success: `Deleted ${project.name}`,
      run: async () => {
        await api.deleteProject(ws() ?? "", project.id);
        projects.reload();
      },
    });

  const newButton = (
    <button type="button" class="primary" onClick={() => setCreating(true)}>
      New project
    </button>
  );

  return (
    <Page
      title="Projects"
      lede="A project holds the secrets, and later the forms and feeds, of one product or site."
      actions={newButton}
    >
      <Table
        label="Projects"
        rows={projects.data()}
        error={projects.error()}
        empty={
          <EmptyState title="No projects yet" action={newButton}>
            Create the first one to start adding secrets.
          </EmptyState>
        }
        columns={[
          {
            key: "name",
            label: "Name",
            width: "minmax(0, 3fr)",
            cell: (p) => (
              <a href={open(p)} onClick={(e) => follow(e, open(p))}>
                {p.name}
              </a>
            ),
          },
          {
            key: "slug",
            label: "Slug",
            width: "minmax(0, 2fr)",
            cell: (p) => <code>{p.slug}</code>,
          },
          {
            key: "created",
            label: "Created",
            width: "130px",
            cell: (p) => formatDate(p.created_at),
          },
          {
            key: "actions",
            label: "Actions",
            actions: true,
            width: "170px",
            end: true,
            cell: (p) => (
              <span class="row row-end">
                <button
                  type="button"
                  class="quiet"
                  aria-label={`Rename ${p.name}`}
                  onClick={() => setRenaming(p)}
                >
                  Rename
                </button>
                <Show when={admin()}>
                  <button
                    type="button"
                    class="danger"
                    aria-label={`Delete ${p.name}`}
                    onClick={() => void remove(p)}
                  >
                    Delete
                  </button>
                </Show>
              </span>
            ),
          },
        ]}
      />
      <Show when={creating()}>
        <NewProject
          ws={ws() ?? ""}
          onDone={() => {
            setCreating(false);
            projects.reload();
          }}
          onCancel={() => setCreating(false)}
        />
      </Show>
      <Show when={renaming()}>
        {(project) => (
          <RenameProject
            ws={ws() ?? ""}
            project={project()}
            onDone={() => {
              setRenaming(undefined);
              projects.reload();
            }}
            onCancel={() => setRenaming(undefined)}
          />
        )}
      </Show>
    </Page>
  );
}

function NewProject(props: { ws: string; onDone: () => void; onCancel: () => void }) {
  const [name, setName] = createSignal("");
  const submit = createSubmit("Creating...", async () => {
    await api.createProject(props.ws, name().trim());
    props.onDone();
  });
  return (
    <Dialog
      title="New project"
      primary="Create project"
      working={submit.working() ?? ""}
      error={submit.error() ?? ""}
      disabled={!name().trim()}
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

function RenameProject(props: {
  ws: string;
  project: Project;
  onDone: () => void;
  onCancel: () => void;
}) {
  const [name, setName] = createSignal(props.project.name);
  const submit = createSubmit("Saving...", async () => {
    await api.renameProject(props.ws, props.project.id, name().trim());
    props.onDone();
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
