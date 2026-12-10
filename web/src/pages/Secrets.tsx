import { Show, createSignal } from "solid-js";
import { type SecretInfo, api } from "../api";
import { formatDate } from "../format";
import { createLoad } from "../load";
import { here } from "../shell/where";
import { Dialog } from "../ui/Dialog";
import { EmptyState } from "../ui/EmptyState";
import { useCreateIntent } from "../ui/intent";
import { AddIcon, DeleteIcon, ReplaceIcon, SecretsIcon } from "../ui/icons";
import { Page } from "../ui/Page";
import { act, createSubmit } from "../ui/submit";
import { Table } from "../ui/Table";
import { validSecretName, validSecretValue } from "./secretName";

type Editing = { name?: string };

export default function Secrets() {
  const ids = () => {
    const { ws, p } = here();
    return ws && p ? { ws, p } : undefined;
  };
  const secrets = createLoad(
    () => {
      const at = ids();
      return at ? `${at.ws}/${at.p}` : undefined;
    },
    async () => {
      const at = ids();
      return at ? (await api.secrets(at.ws, at.p)).items : [];
    },
  );
  const [editing, setEditing] = createSignal<Editing | undefined>(undefined);
  useCreateIntent(() => setEditing({}));

  const remove = (secret: SecretInfo) => {
    const at = ids();
    if (!at) return;
    return act({
      confirm: {
        title: "Delete secret",
        body: `${secret.name} will be deleted. Anything that reads it stops working.`,
        action: "Delete secret",
        danger: true,
      },
      failed: "Couldn't delete the secret",
      success: `Deleted ${secret.name}`,
      run: async () => {
        await api.deleteSecret(at.ws, at.p, secret.name);
        secrets.reload();
      },
    });
  };

  const addButton = (
    <button type="button" class="primary with-icon" onClick={() => setEditing({})}>
      <AddIcon aria-hidden="true" />
      Set secret
    </button>
  );

  return (
    <Page
      icon={SecretsIcon}
      title="Secrets"
      lede="Secrets are sealed when they are stored. The list shows names only: a value can be replaced, never read."
      actions={addButton}
    >
      <Table
        label="Secrets"
        rows={secrets.data()}
        error={secrets.error()}
        empty={
          <EmptyState title="No secrets yet" action={addButton}>
            Add one by name. Scripts and verifiers refer to it by that name.
          </EmptyState>
        }
        columns={[
          {
            key: "name",
            label: "Name",
            width: "minmax(0, 3fr)",
            cell: (s) => <code>{s.name}</code>,
          },
          {
            key: "updated",
            label: "Updated",
            width: "130px",
            cell: (s) => formatDate(s.updated_at),
          },
          {
            key: "actions",
            label: "Actions",
            actions: true,
            width: "170px",
            end: true,
            cell: (s) => (
              <span class="row row-end">
                <button
                  type="button"
                  class="quiet icon-button"
                  aria-label={`Replace ${s.name}`}
                  title={`Replace ${s.name}`}
                  onClick={() => setEditing({ name: s.name })}
                >
                  <ReplaceIcon aria-hidden="true" />
                </button>
                <button
                  type="button"
                  class="danger icon-button"
                  aria-label={`Delete ${s.name}`}
                  title={`Delete ${s.name}`}
                  onClick={() => void remove(s)}
                >
                  <DeleteIcon aria-hidden="true" />
                </button>
              </span>
            ),
          },
        ]}
      />
      <Show when={editing()}>
        {(edit) => (
          <PutSecret
            {...(edit().name ? { fixed: edit().name } : {})}
            ids={ids()}
            onDone={() => {
              setEditing(undefined);
              secrets.reload();
            }}
            onCancel={() => setEditing(undefined)}
          />
        )}
      </Show>
    </Page>
  );
}

function PutSecret(props: {
  fixed?: string;
  ids: { ws: string; p: string } | undefined;
  onDone: () => void;
  onCancel: () => void;
}) {
  const [name, setName] = createSignal(props.fixed ?? "");
  const [value, setValue] = createSignal("");
  const submit = createSubmit("Saving...", async () => {
    if (!props.ids) return;
    await api.putSecret(props.ids.ws, props.ids.p, name(), value());
    props.onDone();
  });
  return (
    <Dialog
      title={props.fixed ? `Replace ${props.fixed}` : "Set secret"}
      primary="Save secret"
      working={submit.working() ?? ""}
      error={submit.error() ?? ""}
      disabled={!validSecretName(name()) || !validSecretValue(value())}
      onPrimary={() => void submit.run()}
      onCancel={props.onCancel}
    >
      <label class="field">
        <span>name</span>
        <input
          autofocus={!props.fixed}
          disabled={!!props.fixed}
          maxlength="64"
          autocomplete="off"
          spellcheck={false}
          value={name()}
          onInput={(e) => setName(e.currentTarget.value)}
        />
        <Show when={!props.fixed}>
          <p class="field-hint">Letters, digits and underscores, starting with a letter.</p>
        </Show>
      </label>
      <label class="field">
        <span>value</span>
        <input
          type="password"
          autofocus={!!props.fixed}
          autocomplete="new-password"
          spellcheck={false}
          value={value()}
          onInput={(e) => setValue(e.currentTarget.value)}
        />
        <p class="field-hint">Up to 4 KiB. It is never shown again.</p>
      </label>
    </Dialog>
  );
}
