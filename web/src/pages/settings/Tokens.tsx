import { Show, createSignal } from "solid-js";
import { type TokenExpiry, type TokenLevel, type TokenView, api } from "../../api";
import { formatAgo, formatExpiry } from "../../format";
import { createLoad } from "../../load";
import { CopyField } from "../../ui/CopyField";
import { Dialog } from "../../ui/Dialog";
import { EmptyState } from "../../ui/EmptyState";
import { useCreateIntent } from "../../ui/intent";
import { Select } from "../../ui/Select";
import { act, createSubmit } from "../../ui/submit";
import { Table } from "../../ui/Table";
import { validTokenName } from "./inputs";

const EXPIRIES: { value: TokenExpiry; label: string }[] = [
  { value: "30d", label: "30 days" },
  { value: "7d", label: "7 days" },
  { value: "1d", label: "1 day" },
  { value: "90d", label: "90 days" },
  { value: "365d", label: "1 year" },
  { value: "never", label: "Never" },
];

const LEVELS: { value: TokenLevel; label: string }[] = [
  { value: "read", label: "Read" },
  { value: "write", label: "Read and write" },
];

export default function Tokens(props: { ws: string }) {
  const tokens = createLoad(
    () => props.ws,
    async (ws) => (await api.tokens(ws)).items,
  );
  const [creating, setCreating] = createSignal(false);
  useCreateIntent(() => setCreating(true));

  const revoke = (token: TokenView) =>
    act({
      confirm: {
        title: "Revoke token",
        body: `${token.name} stops working at once. Anything using it needs a new token.`,
        action: "Revoke token",
        danger: true,
      },
      failed: "Couldn't revoke the token",
      success: `Revoked ${token.name}`,
      run: async () => {
        await api.revokeToken(props.ws, token.id);
        tokens.reload();
      },
    });

  const newButton = (
    <button type="button" class="primary" onClick={() => setCreating(true)}>
      New token
    </button>
  );

  return (
    <div class="block">
      <div class="row row-between">
        <div>
          <h2>API tokens</h2>
          <p class="fine">
            A token belongs to this workspace. Read tokens read; write tokens also change things.
          </p>
        </div>
        {newButton}
      </div>
      <Table
        label="API tokens"
        rows={tokens.data()}
        error={tokens.error()}
        empty={
          <EmptyState title="No API tokens" action={newButton}>
            Create one for a script, an agent or the Terraform provider.
          </EmptyState>
        }
        columns={[
          { key: "name", label: "Name", width: "minmax(0, 2fr)", cell: (t) => t.name },
          {
            key: "prefix",
            label: "Token",
            width: "minmax(0, 1.5fr)",
            cell: (t) => <code>{t.display_prefix}...</code>,
          },
          {
            key: "level",
            label: "Access",
            width: "130px",
            cell: (t) => (t.level === "write" ? "Read and write" : "Read"),
          },
          {
            key: "used",
            label: "Last used",
            width: "130px",
            cell: (t) => formatAgo(t.last_used_at),
          },
          {
            key: "expires",
            label: "Expires",
            width: "120px",
            cell: (t) => formatExpiry(t.expires_at),
          },
          {
            key: "actions",
            label: "Actions",
            actions: true,
            width: "90px",
            end: true,
            cell: (t) => (
              <button
                type="button"
                class="danger"
                aria-label={`Revoke ${t.name}`}
                onClick={() => void revoke(t)}
              >
                Revoke
              </button>
            ),
          },
        ]}
      />
      <Show when={creating()}>
        <NewToken
          ws={props.ws}
          onClose={() => {
            setCreating(false);
            tokens.reload();
          }}
        />
      </Show>
    </div>
  );
}

function NewToken(props: { ws: string; onClose: () => void }) {
  const [name, setName] = createSignal("");
  const [level, setLevel] = createSignal<TokenLevel>("read");
  const [expiry, setExpiry] = createSignal<TokenExpiry>("30d");
  const [secret, setSecret] = createSignal<string | undefined>(undefined);
  const submit = createSubmit("Creating...", async () => {
    const created = await api.createToken(props.ws, {
      name: name().trim(),
      level: level(),
      expires_in: expiry(),
    });
    setSecret(created.secret);
  });
  return (
    <Show
      when={secret()}
      fallback={
        <Dialog
          title="New API token"
          primary="Create token"
          working={submit.working() ?? ""}
          error={submit.error() ?? ""}
          disabled={!validTokenName(name())}
          onPrimary={() => void submit.run()}
          onCancel={props.onClose}
        >
          <label class="field">
            <span>name</span>
            <input
              autofocus
              maxlength="64"
              autocomplete="off"
              placeholder="What it is for"
              value={name()}
              onInput={(e) => setName(e.currentTarget.value)}
            />
          </label>
          <label class="field">
            <span>access</span>
            <Select<TokenLevel>
              label="Access"
              value={level()}
              options={LEVELS}
              onChange={setLevel}
            />
          </label>
          <label class="field">
            <span>expires after</span>
            <Select<TokenExpiry>
              label="Expires after"
              value={expiry()}
              options={EXPIRIES}
              onChange={setExpiry}
            />
          </label>
        </Dialog>
      }
    >
      {(value) => (
        <Dialog title="Your new token" primary="Done" onCancel={props.onClose}>
          <p>Copy the token now. It is shown only once.</p>
          <CopyField label="API token" value={value()} />
        </Dialog>
      )}
    </Show>
  );
}
