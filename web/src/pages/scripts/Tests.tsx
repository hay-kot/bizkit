import { For, Show, createSignal } from "solid-js";
import { type CaseResult, type HookInfo, api } from "../../api";
import { EmptyState } from "../../ui/EmptyState";
import { Select } from "../../ui/Select";
import { formatDuration, outputText } from "./model";
import { type DraftCase, OUTCOME_WORDS, blankCase, fetchCallText, toSavedList } from "./testCases";

function Result(props: { result: CaseResult }) {
  const r = () => props.result;
  return (
    <div class="test-result" role="region" aria-label={`Result of ${r().name}`}>
      <dl class="facts">
        <dt>outcome</dt>
        <dd>{OUTCOME_WORDS[r().outcome]}</dd>
        <dt>duration</dt>
        <dd>{formatDuration(r().duration_ms)}</dd>
      </dl>
      <Show when={r().reason}>
        <h4>reason</h4>
        <pre class="run-text" tabindex="0" aria-label="Reason">
          {r().reason}
        </pre>
      </Show>
      <Show when={r().error}>
        <h4>error</h4>
        <pre class="run-text" tabindex="0" aria-label="Error">
          {r().error}
        </pre>
      </Show>
      <h4>output</h4>
      <pre class="run-text" tabindex="0" aria-label="Output">
        {outputText(r().output) || "Nothing returned."}
      </pre>
      <h4>logs</h4>
      <pre class="run-text" tabindex="0" aria-label="Logs">
        {r().logs.length > 0 ? r().logs.join("\n") : "Nothing logged."}
      </pre>
      <h4>fetch calls</h4>
      <Show
        when={r().fetch_calls.length > 0}
        fallback={
          <pre class="run-text" tabindex="0" aria-label="Fetch calls">
            No fetch calls.
          </pre>
        }
      >
        <For each={r().fetch_calls}>
          {(call, index) => (
            <pre class="run-text" tabindex="0" aria-label={`Fetch call ${index() + 1}`}>
              {fetchCallText(call)}
            </pre>
          )}
        </For>
      </Show>
    </div>
  );
}

function CaseForm(props: {
  hook: HookInfo;
  draft: DraftCase;
  onChange: (patch: Partial<DraftCase>) => void;
  onDelete: () => void;
}) {
  const d = () => props.draft;
  const sync = () => props.hook.kind === "sync";
  return (
    <div class="case-form">
      <div class="stack form-column">
        <label class="field">
          <span>case name</span>
          <input
            maxlength="120"
            autocomplete="off"
            value={d().name}
            onInput={(e) => props.onChange({ name: e.currentTarget.value })}
          />
        </label>
        <label class="field">
          <span>input (JSON)</span>
          <textarea
            class="code-input is-short"
            spellcheck={false}
            autocomplete="off"
            value={d().input}
            onInput={(e) => props.onChange({ input: e.currentTarget.value })}
          />
        </label>
        <label class="field">
          <span>expect</span>
          <Select
            label="Expect"
            value={d().expect}
            disabled={!sync()}
            options={[
              { value: "any", label: "No error" },
              { value: "output", label: "Output equals" },
            ]}
            onChange={(expect) => props.onChange({ expect })}
          />
        </label>
        <Show when={!sync()}>
          <p class="field-hint">
            This point ignores the return value, so a case only checks for errors.
          </p>
        </Show>
        <Show when={d().expect === "output"}>
          <label class="field">
            <span>expected output (JSON)</span>
            <textarea
              class="code-input is-short"
              spellcheck={false}
              autocomplete="off"
              value={d().output}
              onInput={(e) => props.onChange({ output: e.currentTarget.value })}
            />
          </label>
        </Show>
        <label class="field">
          <span>logs contain</span>
          <input
            autocomplete="off"
            value={d().logsContain}
            onInput={(e) => props.onChange({ logsContain: e.currentTarget.value })}
          />
        </label>
        <Show when={props.hook.caps.secrets}>
          <label class="field">
            <span>test secrets (JSON)</span>
            <textarea
              class="code-input is-short"
              spellcheck={false}
              autocomplete="off"
              placeholder='{"DISCORD_WEBHOOK_URL": "https://example.com/hook"}'
              value={d().secrets}
              onInput={(e) => props.onChange({ secrets: e.currentTarget.value })}
            />
          </label>
          <p class="field-hint">
            A test reads each project secret as {"<NAME>"}. Set a value here where the script needs
            another shape, such as a URL. These are test values, not your secrets.
          </p>
        </Show>
        <Show when={props.hook.caps.fetch}>
          <label class="field">
            <span>fetch status</span>
            <input
              inputmode="numeric"
              autocomplete="off"
              placeholder="200"
              value={d().fetchStatus}
              onInput={(e) => props.onChange({ fetchStatus: e.currentTarget.value })}
            />
          </label>
          <label class="field">
            <span>fetch body</span>
            <input
              autocomplete="off"
              value={d().fetchBody}
              onInput={(e) => props.onChange({ fetchBody: e.currentTarget.value })}
            />
          </label>
          <p class="field-hint">
            ctx.fetch sends nothing in a test. It records the call and answers with this status and
            body.
          </p>
        </Show>
      </div>
      <div class="case-delete">
        <button type="button" class="danger" onClick={props.onDelete}>
          Delete case
        </button>
      </div>
    </div>
  );
}

/**
 * The test cases of a script, saved or not: add, edit and delete them, and run them against the source as it stands in
 * the editor. The cases save with the script. A run sends nothing and records nothing.
 */
export function Tests(props: {
  ws: string;
  p: string;
  /** Undefined before the script's first save: a run then sends the hook point instead. */
  scriptId: string | undefined;
  hook: HookInfo;
  source: string;
  cases: DraftCase[];
  onCases: (cases: DraftCase[]) => void;
}) {
  const [selected, setSelected] = createSignal<string | undefined>(undefined);
  const [results, setResults] = createSignal<Map<string, CaseResult>>(new Map());
  const [running, setRunning] = createSignal(false);
  const [failure, setFailure] = createSignal<string | undefined>(undefined);

  const draft = () => props.cases.find((c) => c.key === selected());
  const change = (key: string, patch: Partial<DraftCase>) =>
    props.onCases(props.cases.map((c) => (c.key === key ? { ...c, ...patch } : c)));
  const add = () => {
    const made = blankCase(
      props.hook,
      props.cases.map((c) => c.name),
    );
    props.onCases([...props.cases, made]);
    setSelected(made.key);
  };
  const remove = (key: string) => {
    props.onCases(props.cases.filter((c) => c.key !== key));
    setSelected(undefined);
  };

  const run = async () => {
    const list = toSavedList(props.cases);
    if ("error" in list) {
      setFailure(list.error);
      return;
    }
    const keys = props.cases.map((c) => c.key);
    setRunning(true);
    setFailure(undefined);
    try {
      const done = await api.testScript(props.ws, props.p, {
        ...(props.scriptId ? { script_id: props.scriptId } : { hook: props.hook.id }),
        source: props.source,
        cases: list.cases,
      });
      // Results come back one per case, in order. Keying them by the draft's key keeps a
      // result on its case when the case is renamed after the run.
      setResults(new Map(done.results.map((r, i) => [keys[i] ?? r.name, r])));
    } catch (error) {
      setFailure(error instanceof Error ? error.message : String(error));
    } finally {
      setRunning(false);
    }
  };
  const resultOf = (c: DraftCase) => results().get(c.key);

  return (
    <div class="block" role="region" aria-label="Tests">
      <div class="runs-head">
        <h2>Tests</h2>
        <div class="row">
          <button type="button" onClick={add}>
            Add test case
          </button>
          <button
            type="button"
            disabled={props.cases.length === 0 || running()}
            onClick={() => void run()}
          >
            {running() ? "Running..." : "Run tests"}
          </button>
        </div>
      </div>
      <p class="field-hint">
        Cases run on the source above, saved or not. Nothing is sent and no run is recorded.
        ctx.fetch is answered from the case, and secrets read as {"<NAME>"}. Cases save with the
        script, on its first save too.
      </p>
      <Show when={failure()}>
        <p class="error" role="alert">
          {failure()}
        </p>
      </Show>
      <Show
        when={props.cases.length > 0}
        fallback={
          <EmptyState title="No test cases">
            Add a case to check the script against sample input.
          </EmptyState>
        }
      >
        <ul class="case-list" aria-label="Test cases">
          <For each={props.cases}>
            {(c) => (
              <li>
                <button
                  type="button"
                  class="link"
                  aria-pressed={selected() === c.key ? "true" : "false"}
                  onClick={() => setSelected(selected() === c.key ? undefined : c.key)}
                >
                  {c.name || "Unnamed case"}
                </button>
                <Show when={resultOf(c)}>
                  {(r) => (
                    <span
                      class={{
                        chip: true,
                        "chip-ok": r().outcome === "pass",
                        "chip-bad": r().outcome !== "pass",
                      }}
                    >
                      {OUTCOME_WORDS[r().outcome]}
                    </span>
                  )}
                </Show>
              </li>
            )}
          </For>
        </ul>
      </Show>
      <Show when={draft()}>
        {(d) => (
          <div class="case-detail">
            <CaseForm
              hook={props.hook}
              draft={d()}
              onChange={(patch) => change(d().key, patch)}
              onDelete={() => remove(d().key)}
            />
            <Show when={resultOf(d())}>{(r) => <Result result={r()} />}</Show>
          </div>
        )}
      </Show>
    </div>
  );
}
