import { Show, createSignal } from "solid-js";
import { createSubmit } from "../../ui/submit";
import { feedsApi } from "./api";
import { parseHeaderLines, verifyAnswer } from "./model";

/** Runs the feed's verifier on a pasted request. Nothing is stored and no secret is shown. */
export function TestVerify(props: { ws: string; p: string; feedId: string }) {
  const [headers, setHeaders] = createSignal("");
  const [body, setBody] = createSignal("");
  const [answer, setAnswer] = createSignal<{ ok: boolean; text: string } | undefined>(undefined);

  const run = createSubmit("Checking...", async () => {
    setAnswer(undefined);
    const parsed = parseHeaderLines(headers());
    if ("problem" in parsed) throw new Error(parsed.problem);
    const result = await feedsApi.testVerify(props.ws, props.p, props.feedId, {
      headers: parsed.headers,
      body: body(),
    });
    setAnswer({ ok: result.ok, text: verifyAnswer(result) });
  });

  return (
    <div class="block">
      <h2>Test a delivery</h2>
      <p class="fine">
        Paste the headers and the body of a request and see what the verifier says. It uses the
        saved verifier and its secrets. Nothing is stored.
      </p>
      <div class="stack form-column">
        <label class="field">
          <span>headers, one per line</span>
          <textarea
            class="field-options"
            spellcheck={false}
            autocomplete="off"
            placeholder="Name: value"
            value={headers()}
            onInput={(e) => setHeaders(e.currentTarget.value)}
          />
        </label>
        <label class="field">
          <span>body</span>
          <textarea
            class="field-options"
            spellcheck={false}
            autocomplete="off"
            value={body()}
            onInput={(e) => setBody(e.currentTarget.value)}
          />
        </label>
        <Show when={run.error()}>
          <p class="error" role="alert">
            {run.error()}
          </p>
        </Show>
        <Show when={answer()}>
          {(result) => (
            <p
              role="status"
              aria-label="Test result"
              class={{ "verify-answer": true, "is-ok": result().ok }}
            >
              {result().text}
            </p>
          )}
        </Show>
        <div class="row">
          <button
            type="button"
            class="primary"
            disabled={!!run.working()}
            onClick={() => void run.run()}
          >
            {run.working() ?? "Run test"}
          </button>
        </div>
      </div>
    </div>
  );
}
