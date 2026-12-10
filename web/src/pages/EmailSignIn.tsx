import { Show, createSignal } from "solid-js";
import { verifyEmailSignIn, verifyMessage } from "../emailSignIn";
import { location } from "../router";

/** The page the mailed link opens. It posts only on a click, so a mail scanner that opens links can't use the key up. */
export default function EmailSignIn() {
  const token = () => location().query.get("token");
  const [busy, setBusy] = createSignal(false);
  const [problem, setProblem] = createSignal<string | undefined>(undefined);

  const finish = async () => {
    const key = token();
    if (busy()) return;
    if (!key) {
      setProblem(verifyMessage("expired", "link"));
      return;
    }
    setBusy(true);
    setProblem(undefined);
    const result = await verifyEmailSignIn({ token: key });
    if (result.ok) {
      // A full navigation, so the page loads with the session cookie.
      window.location.assign(result.next);
      return;
    }
    setBusy(false);
    setProblem(verifyMessage(result.problem, "link"));
  };

  return (
    <main class="band body-band">
      <div class="wrap card-wrap">
        <section class="card">
          <p class="label">sign in</p>
          <h1>Finish signing in</h1>
          <p class="lede">Press the button to sign in to bizkit.</p>
          <Show when={problem()}>
            {(words) => (
              <p class="error" role="alert">
                {words()}
              </p>
            )}
          </Show>
          <div class="actions">
            <button type="button" class="primary" disabled={busy()} onClick={() => void finish()}>
              Sign in
            </button>
            <Show when={problem()}>
              <a class="quiet" href="/sign-in">
                Back to sign in
              </a>
            </Show>
          </div>
        </section>
      </div>
    </main>
  );
}
