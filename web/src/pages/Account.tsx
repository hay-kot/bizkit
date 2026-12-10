import { Show } from "solid-js";
import { type SessionView, api } from "../api";
import { describeAgent, formatAgo, formatDate } from "../format";
import { createLoad } from "../load";
import { account, signOut } from "../session";
import { AccountIcon } from "../ui/icons";
import { Page } from "../ui/Page";
import { act } from "../ui/submit";
import { Table } from "../ui/Table";

export default function Account() {
  return (
    <Page
      icon={AccountIcon}
      title="Account"
      actions={
        <button
          type="button"
          class="quiet"
          onClick={() => void act({ failed: "Couldn't sign out", run: signOut })}
        >
          Sign out
        </button>
      }
    >
      <div class="block">
        <h2>Profile</h2>
        <p class="fine">
          Google sign-in sets your name. With email sign-in only, your name is your address.
        </p>
        <Show when={account()}>
          {(who) => (
            <dl class="facts">
              <dt>Name</dt>
              <dd>{who().name}</dd>
              <dt>Email</dt>
              <dd>{who().email}</dd>
              <Show when={who().hd}>
                {(hd) => (
                  <>
                    <dt>Domain</dt>
                    <dd>{hd()}</dd>
                  </>
                )}
              </Show>
              <dt>Joined</dt>
              <dd>{formatDate(who().created_at)}</dd>
            </dl>
          )}
        </Show>
      </div>
      <Sessions />
    </Page>
  );
}

function Sessions() {
  const sessions = createLoad(
    () => true,
    async () => (await api.sessions()).items,
  );
  const revoke = (session: SessionView) =>
    act({
      confirm: {
        title: "Sign out this device",
        body: `${describeAgent(session.user_agent)} will need to sign in again.`,
        action: "Sign out device",
        danger: true,
      },
      failed: "Couldn't sign out that device",
      success: "Signed out that device",
      run: async () => {
        await api.revokeSession(session.id);
        sessions.reload();
      },
    });
  return (
    <div class="block">
      <h2>Sessions</h2>
      <p class="fine">The devices signed in to your account.</p>
      <Table
        label="Sessions"
        rows={sessions.data()}
        error={sessions.error()}
        columns={[
          {
            key: "device",
            label: "Device",
            width: "minmax(0, 3fr)",
            cell: (s) => (
              <span class="name-cell">
                {describeAgent(s.user_agent)}
                <Show when={s.current}>
                  <span class="chip chip-accent">This device</span>
                </Show>
              </span>
            ),
          },
          {
            key: "seen",
            label: "Last active",
            width: "150px",
            cell: (s) => formatAgo(s.last_seen_at),
          },
          {
            key: "expires",
            label: "Expires",
            width: "130px",
            cell: (s) => formatDate(s.expires_at),
          },
          {
            key: "actions",
            label: "Actions",
            actions: true,
            width: "110px",
            end: true,
            cell: (s) => (
              <button
                type="button"
                class="quiet"
                disabled={s.current}
                title={s.current ? "Use Sign out for the device you are on" : undefined}
                aria-label={`Sign out ${describeAgent(s.user_agent)}`}
                onClick={() => void revoke(s)}
              >
                Sign out
              </button>
            ),
          },
        ]}
      />
    </div>
  );
}
