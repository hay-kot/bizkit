import { Show, createSignal } from "solid-js";
import { type Form, api } from "../api";
import { formatAgo, formatDate } from "../format";
import { createLoad } from "../load";
import { follow, navigate } from "../router";
import { EmptyState } from "../ui/EmptyState";
import { useCreateIntent } from "../ui/intent";
import { AddIcon, FormsIcon, OkIcon } from "../ui/icons";
import { Page } from "../ui/Page";
import { Table } from "../ui/Table";
import { CreateForm } from "./forms/CreateForm";
import { formIds } from "./forms/ids";

const enc = encodeURIComponent;

export default function Forms() {
  const loaded = createLoad(
    () => {
      const at = formIds();
      return at ? `${at.ws}/${at.p}` : undefined;
    },
    async () => {
      const at = formIds();
      return at ? (await api.forms(at.ws, at.p)).items : [];
    },
  );
  const [creating, setCreating] = createSignal(false);
  useCreateIntent(() => setCreating(true));

  const formPath = (id: string) => {
    const at = formIds();
    return at ? `/w/${enc(at.ws)}/p/${enc(at.p)}/forms/${enc(id)}` : "#";
  };

  const newButton = (
    <button type="button" class="primary with-icon" onClick={() => setCreating(true)}>
      <AddIcon aria-hidden="true" />
      New form
    </button>
  );

  return (
    <Page
      icon={FormsIcon}
      title="Forms"
      lede="A form is a public address your pages post to. Each post is stored as a submission you can read here."
      actions={newButton}
    >
      <Table<Form>
        label="Forms"
        rows={loaded.data()}
        error={loaded.error()}
        empty={
          <EmptyState title="No forms yet" action={newButton}>
            Create a form, then paste its HTML snippet into your site.
          </EmptyState>
        }
        columns={[
          {
            key: "name",
            label: "Name",
            width: "minmax(0, 3fr)",
            cell: (f) => (
              <a href={formPath(f.id)} onClick={(e) => follow(e, formPath(f.id))}>
                {f.name}
              </a>
            ),
          },
          {
            key: "state",
            label: "State",
            width: "110px",
            cell: (f) => (
              <span class={{ chip: true, "chip-accent": f.enabled }}>
                <Show when={f.enabled}>
                  <OkIcon size={12} aria-hidden="true" />
                </Show>
                {f.enabled ? "Enabled" : "Disabled"}
              </span>
            ),
          },
          {
            key: "inbox",
            label: "Inbox",
            width: "80px",
            end: true,
            cell: (f) => f.counts.inbox,
          },
          {
            key: "spam",
            label: "Spam",
            width: "80px",
            end: true,
            cell: (f) => f.counts.spam,
          },
          {
            key: "last",
            label: "Last submission",
            width: "150px",
            end: true,
            cell: (f) => (f.last_submission_at ? formatAgo(f.last_submission_at) : "None"),
          },
          {
            key: "created",
            label: "Created",
            width: "120px",
            end: true,
            cell: (f) => formatDate(f.created_at),
          },
        ]}
      />
      <Show when={creating() && formIds()}>
        {(at) => (
          <CreateForm
            ws={at().ws}
            p={at().p}
            onCancel={() => setCreating(false)}
            onDone={(id) => {
              setCreating(false);
              navigate(formPath(id));
            }}
          />
        )}
      </Show>
    </Page>
  );
}
