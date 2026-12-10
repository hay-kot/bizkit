import { Show } from "solid-js";
import { safeNext } from "../next";
import { location } from "../router";
import { SignInMethods, createMethods } from "./SignInMethods";
import { signInLede, signInMessage } from "./signInMessage";

export default function SignIn() {
  const message = () => signInMessage(location().query.get("error"));
  const next = () => safeNext(location().query.get("next"));
  const { methods, failed, retry } = createMethods();
  return (
    <main class="band body-band">
      <div class="wrap card-wrap">
        <section class="card">
          <p class="label">sign in</p>
          <h1>Sign in to bizkit</h1>
          <p class="lede">{signInLede(methods() ?? { google: true, email: false })}</p>
          <Show when={message()}>
            {(text) => (
              <p class="error" role="alert">
                {text()}
              </p>
            )}
          </Show>
          <SignInMethods methods={methods()} failed={failed()} onRetry={retry} next={next()} />
        </section>
      </div>
    </main>
  );
}
