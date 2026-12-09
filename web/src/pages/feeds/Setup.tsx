import { For, Show } from "solid-js";
import { CopyField } from "../../ui/CopyField";
import type { Feed } from "./api";
import { verifierLabel, verifierSecrets, verifierSummary } from "./model";

/** Where to point the sender, and how deliveries are checked. */
export function Setup(props: { feed: Feed }) {
  const secrets = () => verifierSecrets(props.feed.verifier);
  return (
    <div class="block stack">
      <div class="stack">
        <h2>Ingest URL</h2>
        <CopyField label="Ingest URL" value={props.feed.ingest_url} />
        <Show
          when={
            props.feed.verifier.kind !== "none" &&
            props.feed.verifier.kind !== "script" &&
            props.feed.verifier.preset === "github"
          }
        >
          <p class="field-hint">
            Point your GitHub webhook here, content type application/json, secret = the value of{" "}
            <code>{secrets()[0]}</code>.
          </p>
        </Show>
      </div>
      <div class="stack">
        <h2>Verifier</h2>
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
      </div>
    </div>
  );
}
