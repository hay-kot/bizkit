import { For, Show } from "solid-js";
import { type TargetKind, api } from "../../api";
import { createLoad } from "../../load";
import { Select } from "../../ui/Select";

/**
 * Which entities a script runs for: every one of the kind, or the ones ticked. The list of entities loads when
 * the person asks for "chosen" ones, from the project the page is in.
 */
export function Targets(props: {
  ws: string;
  p: string;
  kind: TargetKind;
  every: boolean;
  picked: string[];
  onEvery: (every: boolean) => void;
  onPicked: (picked: string[]) => void;
}) {
  const options = createLoad(
    () => (props.every ? undefined : `${props.ws}/${props.p}/${props.kind.id}`),
    async () => (await api.targets(props.ws, props.p, props.kind.id)).items,
  );
  const toggle = (id: string, on: boolean) =>
    props.onPicked(on ? [...props.picked, id] : props.picked.filter((x) => x !== id));

  return (
    <div class="field">
      <span>runs for</span>
      <Select
        label="Runs for"
        value={props.every ? "every" : "chosen"}
        options={[
          { value: "every", label: `Every ${props.kind.noun}` },
          { value: "chosen", label: `Chosen ${props.kind.plural}` },
        ]}
        onChange={(value) => props.onEvery(value === "every")}
      />
      <Show when={!props.every}>
        <Show
          when={options.data()}
          fallback={
            <p class="field-hint" role={options.error() ? "alert" : undefined}>
              {options.error() ?? `Loading ${props.kind.plural}...`}
            </p>
          }
        >
          {(items) => (
            <Show
              when={items().length > 0}
              fallback={<p class="field-hint">This project has no {props.kind.plural} yet.</p>}
            >
              <div class="check-list" role="group" aria-label={`Chosen ${props.kind.plural}`}>
                <For each={items()}>
                  {(option) => (
                    <label class="check">
                      <input
                        type="checkbox"
                        checked={props.picked.includes(option.id)}
                        onChange={(e) => toggle(option.id, e.currentTarget.checked)}
                      />
                      <span>{option.label}</span>
                    </label>
                  )}
                </For>
              </div>
            </Show>
          )}
        </Show>
      </Show>
    </div>
  );
}
