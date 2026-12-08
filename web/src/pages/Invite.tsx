import { Show, createSignal } from "solid-js";
import { api } from "../api";
import { roleWords } from "../format";
import { createLoad } from "../load";
import { resolve } from "../modules";
import { googleStartHref } from "../next";
import { location, navigate } from "../router";
import { account, loadWorkspaces } from "../session";
import { Skeleton } from "../ui/Skeleton";
import { toast } from "../ui/toastStore";
import { createSubmit } from "../ui/submit";
import { inviteProblem } from "./invitePage";

export default function Invite() {
  const token = () => resolve(location().path)?.params["token"];
  const preview = createLoad(token, (t) =>
    api.previewInvite(t).catch((e: unknown) => {
      throw new Error(inviteProblem(e), { cause: e });
    }),
  );
  const [accepted, setAccepted] = createSignal(false);
  const accept = createSubmit("Joining...", async () => {
    const t = token();
    if (!t) return;
    try {
      const done = await api.acceptInvite(t);
      await loadWorkspaces();
      setAccepted(true);
      if (done.already_member) toast("You are already a member of this workspace");
      navigate(`/w/${encodeURIComponent(done.workspace_id)}/projects`);
    } catch (error) {
      throw new Error(inviteProblem(error), { cause: error });
    }
  });

  return (
    <main class="band body-band">
      <div class="wrap card-wrap">
        <section class="card" aria-labelledby="invite-title">
          <p class="label">invitation</p>
          <h1 id="invite-title">Join a workspace</h1>
          <Show
            when={preview.data()}
            fallback={
              <Show when={preview.error()} fallback={<Skeleton lines={3} />}>
                {(words) => (
                  <>
                    <p class="error" role="alert">
                      {words()}
                    </p>
                    <div class="actions">
                      <a class="primary with-mark" href="/">
                        Go to your workspaces
                      </a>
                    </div>
                  </>
                )}
              </Show>
            }
          >
            {(offer) => (
              <>
                <p class="lede">
                  You are invited to <strong>{offer().workspace_name}</strong> as{" "}
                  {roleWords(offer().role).toLowerCase()}.
                </p>
                <Show
                  when={account()}
                  fallback={
                    <div class="actions">
                      {/* A full page load: the server answers with a redirect to Google, and comes back here. */}
                      <a
                        class="primary with-mark"
                        href={googleStartHref(`/invite/${encodeURIComponent(token() ?? "")}`)}
                      >
                        Sign in with Google to join
                      </a>
                    </div>
                  }
                >
                  <Show when={accept.error()}>
                    {(words) => (
                      <p class="error" role="alert">
                        {words()}
                      </p>
                    )}
                  </Show>
                  <div class="actions">
                    <button
                      type="button"
                      class="primary"
                      disabled={!!accept.working() || accepted()}
                      onClick={() => void accept.run()}
                    >
                      {accept.working() ?? "Accept invitation"}
                    </button>
                  </div>
                </Show>
              </>
            )}
          </Show>
        </section>
      </div>
    </main>
  );
}
