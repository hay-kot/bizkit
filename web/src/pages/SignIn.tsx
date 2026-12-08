import { Show } from "solid-js";
import { googleStartHref, safeNext } from "../next";
import { location } from "../router";
import { signInMessage } from "./signInMessage";

export default function SignIn() {
  const message = () => signInMessage(location().query.get("error"));
  const next = () => safeNext(location().query.get("next"));
  return (
    <main class="band body-band">
      <div class="wrap card-wrap">
        <section class="card">
          <p class="label">sign in</p>
          <h1>Sign in to bizkit</h1>
          <p class="lede">Use your work Google account. There is no password.</p>
          <Show when={message()}>
            {(text) => (
              <p class="error" role="alert">
                {text()}
              </p>
            )}
          </Show>
          <div class="actions">
            {/* A full page load: the server answers with a redirect to Google. */}
            <a class="primary with-mark" href={googleStartHref(next())}>
              Sign in with Google
            </a>
          </div>
        </section>
      </div>
    </main>
  );
}
