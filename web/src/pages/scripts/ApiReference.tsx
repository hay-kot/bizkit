import { For, Show } from "solid-js";
import type { HookInfo } from "../../api";
import { SidePanel } from "../../ui/SidePanel";
import { failureWords, kindWords } from "./model";

const PANEL = {
  key: "script-reference",
  side: "right",
  default: 420,
  min: 280,
  maxShare: 0.6,
} as const;

type Entry = { name: string; signature: string; summary: string };

function Members(props: { label: string; entries: Entry[] }) {
  return (
    <section aria-label={props.label}>
      <h4>{props.label}</h4>
      <dl class="ref-list">
        <For each={props.entries}>
          {(entry) => (
            <>
              <dt>
                <code>{entry.signature}</code>
              </dt>
              <dd>{entry.summary}</dd>
            </>
          )}
        </For>
      </dl>
    </section>
  );
}

function Fields(props: { label: string; fields: { name: string; doc: string }[]; none: string }) {
  return (
    <section aria-label={props.label}>
      <h4>{props.label}</h4>
      <Show when={props.fields.length > 0} fallback={<p class="field-hint">{props.none}</p>}>
        <dl class="ref-list">
          <For each={props.fields}>
            {(field) => (
              <>
                <dt>
                  <code>{field.name}</code>
                </dt>
                <dd>{field.doc}</dd>
              </>
            )}
          </For>
        </dl>
      </Show>
    </section>
  );
}

/** What a script on one hook point gets and returns: its input and output, `ctx`, the globals and the limits. */
export function ApiReference(props: { hook: HookInfo; onClose: () => void }) {
  return (
    <SidePanel spec={PANEL} label="API reference">
      <div class="ref-panel">
        <div class="run-panel-head">
          <h3>API reference</h3>
          <button type="button" class="quiet" onClick={props.onClose}>
            Close
          </button>
        </div>
        <p class="field-hint">
          {kindWords(props.hook)}. {failureWords(props.hook)}
        </p>
        <Fields
          label="Input"
          fields={props.hook.input}
          none="This point passes no documented input."
        />
        <Fields
          label="Return value"
          fields={props.hook.output}
          none="The return value is ignored."
        />
        <Members label="ctx" entries={props.hook.reference.ctx} />
        <Members label="Globals" entries={props.hook.reference.globals} />
        <section aria-label="Limits">
          <h4>Limits</h4>
          <dl class="facts">
            <For each={props.hook.reference.limits}>
              {(limit) => (
                <>
                  <dt>{limit.name}</dt>
                  <dd>{limit.value}</dd>
                </>
              )}
            </For>
          </dl>
        </section>
      </div>
    </SidePanel>
  );
}
