import { type Member, type Role, api } from "../../api";
import { formatDate } from "../../format";
import { createLoad } from "../../load";
import { navigate } from "../../router";
import { account, forgetWorkspace, loadWorkspaces } from "../../session";
import { Select } from "../../ui/Select";
import { act } from "../../ui/submit";
import { Table } from "../../ui/Table";

const ROLES: { value: Role; label: string }[] = [
  { value: "admin", label: "Admin" },
  { value: "member", label: "Member" },
];

export default function Members(props: { ws: string }) {
  const members = createLoad(
    () => props.ws,
    async (ws) => (await api.members(ws)).items,
  );
  const mine = (member: Member) => member.user_id === account()?.id;

  const setRole = (member: Member, role: Role) =>
    act({
      failed: `Couldn't change ${member.name}'s role`,
      run: async () => {
        try {
          await api.setRole(props.ws, member.user_id, role);
        } finally {
          members.reload();
        }
      },
    });

  const remove = (member: Member) =>
    act({
      confirm: {
        title: "Remove member",
        body: `${member.name} will lose access to this workspace.`,
        action: "Remove member",
        danger: true,
      },
      failed: "Couldn't remove the member",
      success: `Removed ${member.name}`,
      run: async () => {
        await api.removeMember(props.ws, member.user_id);
        members.reload();
      },
    });

  const leave = () =>
    act({
      confirm: {
        title: "Leave workspace",
        body: "You will lose access until someone invites you again.",
        action: "Leave workspace",
        danger: true,
      },
      failed: "Couldn't leave the workspace",
      run: async () => {
        await api.leaveWorkspace(props.ws);
        forgetWorkspace(props.ws);
        await loadWorkspaces();
        navigate("/");
      },
    });

  return (
    <div class="block">
      <h2>Members</h2>
      <p class="fine">A workspace keeps at least one admin.</p>
      <Table
        label="Members"
        rows={members.data()}
        error={members.error()}
        columns={[
          {
            key: "name",
            label: "Member",
            width: "minmax(0, 3fr)",
            cell: (m) => (
              <span class="stack-tight">
                <span>{m.name}</span>
                <span class="fine">{m.email}</span>
              </span>
            ),
          },
          {
            key: "role",
            label: "Role",
            width: "140px",
            cell: (m) => (
              <Select
                label={`Role of ${m.name}`}
                value={m.role}
                options={ROLES}
                onChange={(role) => void setRole(m, role)}
              />
            ),
          },
          { key: "joined", label: "Joined", width: "130px", cell: (m) => formatDate(m.joined_at) },
          {
            key: "actions",
            label: "Actions",
            actions: true,
            width: "110px",
            end: true,
            cell: (m) =>
              mine(m) ? (
                <button
                  type="button"
                  class="danger"
                  aria-label="Leave this workspace"
                  onClick={() => void leave()}
                >
                  Leave
                </button>
              ) : (
                <button
                  type="button"
                  class="danger"
                  aria-label={`Remove ${m.name}`}
                  onClick={() => void remove(m)}
                >
                  Remove
                </button>
              ),
          },
        ]}
      />
    </div>
  );
}
