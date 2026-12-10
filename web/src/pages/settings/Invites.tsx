import { Show, createSignal } from "solid-js";
import { type Invite, type InviteStatus, type Role, api } from "../../api";
import { formatDate, formatUses } from "../../format";
import { createLoad } from "../../load";
import { CopyField } from "../../ui/CopyField";
import { Dialog } from "../../ui/Dialog";
import { EmptyState } from "../../ui/EmptyState";
import { Select } from "../../ui/Select";
import { act, createSubmit } from "../../ui/submit";
import { Table } from "../../ui/Table";
import { validMaxUses } from "./inputs";

const STATUS: Record<InviteStatus, string> = {
  active: "Active",
  revoked: "Revoked",
  expired: "Expired",
  used_up: "Used up",
};

export default function Invites(props: { ws: string }) {
  const invites = createLoad(
    () => props.ws,
    async (ws) => (await api.invites(ws)).items,
  );
  const [creating, setCreating] = createSignal(false);

  const revoke = (invite: Invite) =>
    act({
      confirm: {
        title: "Revoke invite",
        body: "The link stops working for anyone who has not used it yet.",
        action: "Revoke invite",
        danger: true,
      },
      failed: "Couldn't revoke the invite",
      success: "Revoked the invite",
      run: async () => {
        await api.revokeInvite(props.ws, invite.id);
        invites.reload();
      },
    });

  const newButton = (
    <button type="button" class="primary" onClick={() => setCreating(true)}>
      New invite link
    </button>
  );

  return (
    <div class="block">
      <div class="row row-between">
        <div>
          <h2>Invites</h2>
          <p class="fine">
            Anyone with a link joins after signing in with an allowed Google account.
          </p>
        </div>
        {newButton}
      </div>
      <Table
        label="Invites"
        rows={invites.data()}
        error={invites.error()}
        empty={
          <EmptyState title="No invite links" action={newButton}>
            Create a link and send it to the person you want to add.
          </EmptyState>
        }
        columns={[
          { key: "role", label: "Role", width: "minmax(0, 1fr)", cell: (i) => roleLabel(i.role) },
          {
            key: "uses",
            label: "Uses",
            width: "minmax(0, 1fr)",
            cell: (i) => formatUses(i.uses, i.max_uses),
          },
          {
            key: "expires",
            label: "Expires",
            width: "130px",
            cell: (i) => formatDate(i.expires_at),
          },
          {
            key: "status",
            label: "Status",
            width: "100px",
            cell: (i) => (
              <span class={i.status === "active" ? "chip chip-accent" : "chip"}>
                {STATUS[i.status]}
              </span>
            ),
          },
          {
            key: "actions",
            label: "Actions",
            actions: true,
            width: "100px",
            end: true,
            cell: (i) => (
              <Show when={i.status === "active"}>
                <button
                  type="button"
                  class="danger"
                  aria-label={`Revoke the ${roleLabel(i.role).toLowerCase()} invite from ${formatDate(i.created_at)}`}
                  onClick={() => void revoke(i)}
                >
                  Revoke
                </button>
              </Show>
            ),
          },
        ]}
      />
      <Show when={creating()}>
        <NewInvite
          ws={props.ws}
          onClose={() => {
            setCreating(false);
            invites.reload();
          }}
        />
      </Show>
    </div>
  );
}

const roleLabel = (role: Role) => (role === "admin" ? "Admin" : "Member");

function NewInvite(props: { ws: string; onClose: () => void }) {
  const [role, setRole] = createSignal<Role>("member");
  const [uses, setUses] = createSignal("1");
  const [url, setUrl] = createSignal<string | undefined>(undefined);
  const submit = createSubmit("Creating...", async () => {
    const created = await api.createInvite(props.ws, role(), Number(uses()));
    setUrl(created.url);
  });
  return (
    <Show
      when={url()}
      fallback={
        <Dialog
          title="New invite link"
          primary="Create link"
          working={submit.working() ?? ""}
          error={submit.error() ?? ""}
          disabled={!validMaxUses(uses())}
          onPrimary={() => void submit.run()}
          onCancel={props.onClose}
        >
          <label class="field">
            <span>role</span>
            <Select<Role>
              label="Role"
              value={role()}
              onChange={setRole}
              options={[
                { value: "member", label: "Member" },
                { value: "admin", label: "Admin" },
              ]}
            />
          </label>
          <label class="field">
            <span>how many people can use it</span>
            <input
              type="number"
              min="1"
              max="50"
              value={uses()}
              onInput={(e) => setUses(e.currentTarget.value)}
            />
          </label>
        </Dialog>
      }
    >
      {(link) => (
        <Dialog title="Invite link" primary="Done" onCancel={props.onClose}>
          <p>Copy the link now. It is shown only once.</p>
          <CopyField label="Invite link" value={link()} />
        </Dialog>
      )}
    </Show>
  );
}
