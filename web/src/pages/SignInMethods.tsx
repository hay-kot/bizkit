import { Show, createSignal } from "solid-js";
import { api, type SignInMethods as Methods } from "../api";
import {
  codeComplete,
  formatCode,
  startEmailSignIn,
  verifyEmailSignIn,
  verifyMessage,
} from "../emailSignIn";
import { createLoad } from "../load";
import { googleStartHref } from "../next";
import { Skeleton } from "../ui/Skeleton";
import { signInMessage } from "./signInMessage";

/** The sign-in methods the server offers: `methods()` is undefined while loading or after a failure, which `failed()` reports. */
export function createMethods() {
  const load = createLoad(
    () => true,
    (): Promise<Methods> => api.meta().then((meta) => meta.sign_in),
  );
  return { methods: load.data, failed: () => load.error() !== undefined, retry: load.reload };
}

/**
 * The ways to sign in: a Google button, an email form, an "or" between them when both are on, and the
 * unavailable message when neither is. `next` is where to land afterwards.
 */
export function SignInMethods(props: {
  methods: Methods | undefined;
  /** The methods could not be loaded. */
  failed?: boolean;
  onRetry?: () => void;
  next: string;
  googleLabel?: string;
}) {
  return (
    <Show
      when={props.methods}
      fallback={
        <Show when={props.failed} fallback={<Skeleton lines={2} />}>
          <p class="error" role="alert">
            Couldn't load the sign-in options.
          </p>
          <div class="actions">
            <button type="button" class="quiet" onClick={() => props.onRetry?.()}>
              Try again
            </button>
          </div>
        </Show>
      }
    >
      {(methods) => (
        <>
          <Show
            when={methods().google || methods().email}
            fallback={
              <p class="error" role="alert">
                {signInMessage("unavailable")}
              </p>
            }
          >
            <Show when={methods().google}>
              <div class="actions">
                {/* A full page load: the server answers with a redirect to Google. */}
                <a class="primary with-mark" href={googleStartHref(props.next)}>
                  {props.googleLabel ?? "Sign in with Google"}
                </a>
              </div>
            </Show>
            <Show when={methods().google && methods().email}>
              <p class="or-divider" aria-hidden="true">
                or
              </p>
            </Show>
            <Show when={methods().email}>
              <EmailForm next={props.next} />
            </Show>
          </Show>
        </>
      )}
    </Show>
  );
}

function EmailForm(props: { next: string }) {
  const [sent, setSent] = createSignal(false);
  const [email, setEmail] = createSignal("");
  const [code, setCode] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [emailProblem, setEmailProblem] = createSignal<string | undefined>(undefined);
  const [codeProblem, setCodeProblem] = createSignal<string | undefined>(undefined);

  const start = async (event: SubmitEvent) => {
    event.preventDefault();
    if (busy()) return;
    setBusy(true);
    setEmailProblem(undefined);
    const result = await startEmailSignIn(email().trim(), props.next);
    setBusy(false);
    if (result.ok) {
      setCode("");
      setCodeProblem(undefined);
      setSent(true);
    } else {
      setEmailProblem(result.message);
    }
  };

  const haveCode = () => {
    setCode("");
    setCodeProblem(undefined);
    setEmailProblem(undefined);
    setSent(true);
  };

  const verify = async (event: SubmitEvent) => {
    event.preventDefault();
    if (busy()) return;
    setBusy(true);
    setCodeProblem(undefined);
    const result = await verifyEmailSignIn({ email: email().trim(), code: code() });
    if (result.ok) {
      // A full navigation, so the page loads with the session cookie.
      window.location.assign(result.next);
      return;
    }
    setBusy(false);
    setCodeProblem(verifyMessage(result.problem, "code"));
  };

  return (
    <Show
      when={sent()}
      fallback={
        <form class="form" onSubmit={(event) => void start(event)} novalidate>
          <label class="field">
            <span>Email</span>
            <input
              type="email"
              name="email"
              autocomplete="email"
              required
              value={email()}
              aria-invalid={emailProblem() ? "true" : undefined}
              aria-describedby={emailProblem() ? "email-problem" : undefined}
              onInput={(event) => setEmail(event.currentTarget.value)}
            />
          </label>
          <Show when={emailProblem()}>
            {(words) => (
              <p class="error" id="email-problem" role="alert">
                {words()}
              </p>
            )}
          </Show>
          <div class="actions">
            <button type="submit" class="primary" disabled={busy() || email().trim() === ""}>
              Email me a sign-in key
            </button>
            <button
              type="button"
              class="quiet"
              disabled={busy() || !email().includes("@")}
              onClick={haveCode}
            >
              I already have a code
            </button>
          </div>
        </form>
      }
    >
      <form class="form" onSubmit={(event) => void verify(event)} novalidate>
        <h2 class="card-subhead">Check your email</h2>
        <p class="field-hint">
          We sent a sign-in key to <strong>{email().trim()}</strong>. Open the link in the mail in
          this browser, or type the 8-character code here. Both work once.
        </p>
        <label class="field">
          <span>8-character code</span>
          <input
            class="code-entry"
            type="text"
            name="code"
            autocomplete="one-time-code"
            autocapitalize="characters"
            spellcheck={false}
            placeholder="XXXX-XXXX"
            autofocus
            value={code()}
            aria-invalid={codeProblem() ? "true" : undefined}
            aria-describedby={codeProblem() ? "code-problem" : undefined}
            onInput={(event) => {
              const shown = formatCode(event.currentTarget.value);
              event.currentTarget.value = shown;
              setCode(shown);
            }}
          />
        </label>
        <Show when={codeProblem()}>
          {(words) => (
            <p class="error" id="code-problem" role="alert">
              {words()}
            </p>
          )}
        </Show>
        <div class="actions">
          <button type="submit" class="primary" disabled={busy() || !codeComplete(code())}>
            Sign in
          </button>
          <button
            type="button"
            class="quiet"
            onClick={() => {
              setSent(false);
              setCodeProblem(undefined);
            }}
          >
            Use a different email
          </button>
        </div>
      </form>
    </Show>
  );
}
