import { For, Show, createSignal } from "solid-js";
import { createSubmit } from "../../ui/submit";
import { type Feed, feedsApi } from "./api";
import { type Draft, draftOf, draftProblem, sameDraft, verifierInput } from "./draft";
import { verifierLabel, verifierSecrets, verifierSummary } from "./model";
import { presetHint, presetInfo } from "./presets";
import { VerifierFields } from "./VerifierFields";

const CUSTOM_WHY =
  "This feed has a verifier set through the API. Change it there; the page can't edit it.";

/** How deliveries are checked: a summary of the verifier, the provider's setup advice, and a way to change it. */
export function VerifierBlock(props: {
  ws: string;
  p: string;
  feed: Feed;
  secretNames: string[];
  onChanged: () => void;
}) {
  const stored = () => draftOf(props.feed.verifier);
  const [draft, setDraft] = createSignal<Draft | undefined>(undefined);
  const secrets = () => verifierSecrets(props.feed.verifier);
  const provider = () => {
    const v = props.feed.verifier;
    return v.kind === "none" || v.kind === "script" ? undefined : presetInfo(v.preset);
  };

  const save = createSubmit("Saving...", async () => {
    const next = draft();
    if (!next) return;
    await feedsApi.update(props.ws, props.p, props.feed.id, { verifier: verifierInput(next) });
    setDraft(undefined);
    props.onChanged();
  });

  const edit = () => {
    const current = stored();
    if (current) setDraft({ ...current, secrets: [...current.secrets] });
  };
  const dirty = () => {
    const [next, current] = [draft(), stored()];
    return !!next && !!current && !sameDraft(next, current);
  };

  return (
    <div class="block">
      <h2>Verifier</h2>
      <p class="fine">
        Deliveries that fail this check are refused and listed on the Rejections tab.
      </p>
      <Show
        when={draft()}
        fallback={
          <div class="stack">
            <dl class="facts">
              <dt>type</dt>
              <dd>{verifierLabel(props.feed.verifier)}</dd>
              <dt>checks</dt>
              <dd>{verifierSummary(props.feed.verifier)}</dd>
              <Show when={secrets().length > 0}>
                <dt>secrets</dt>
                <dd>
                  <For each={secrets()}>{(name) => <code class="secret-name">{name}</code>}</For>
                </dd>
              </Show>
            </dl>
            <Show when={provider()}>{(info) => <p class="fine">{presetHint(info())}</p>}</Show>
            <div>
              <button
                type="button"
                class="quiet outlined"
                disabled={!stored()}
                title={stored() ? undefined : CUSTOM_WHY}
                onClick={edit}
              >
                Change verifier
              </button>
            </div>
          </div>
        }
      >
        {(current) => (
          <div class="stack form-column">
            <VerifierFields draft={current()} known={props.secretNames} onChange={setDraft} />
            <Show when={save.error()}>
              <p class="error" role="alert">
                {save.error()}
              </p>
            </Show>
            <div class="row">
              <button
                type="button"
                class="primary"
                disabled={!dirty() || draftProblem(current()) !== undefined || !!save.working()}
                onClick={() => void save.run()}
              >
                {save.working() ?? "Save verifier"}
              </button>
              <button type="button" class="quiet" onClick={() => setDraft(undefined)}>
                Cancel
              </button>
            </div>
          </div>
        )}
      </Show>
    </div>
  );
}
