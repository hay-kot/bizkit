import { Show } from "solid-js";
import { type TargetKind } from "../../api";
import { createLoad } from "../../load";
import { Select } from "../../ui/Select";
import { ownersOf } from "./owners";

/** Which item owns the script. The list loads from the project the page is in. */
export function OwnerPicker(props: {
  ws: string;
  p: string;
  kind: TargetKind;
  owner: string;
  onOwner: (id: string) => void;
}) {
  const options = createLoad(
    () => `${props.ws}/${props.p}/${props.kind.id}`,
    async () => {
      const owners = await ownersOf(props.ws, props.p, props.kind.id);
      const first = owners[0];
      if (first && !owners.some((o) => o.id === props.owner)) props.onOwner(first.id);
      return owners;
    },
  );

  return (
    <div class="field">
      <span>{props.kind.noun}</span>
      <Show
        when={options.data()}
        fallback={
          <p class="field-hint" role={options.error() ? "alert" : undefined}>
            {options.error() ?? `Loading ${props.kind.plural}...`}
          </p>
        }
      >
        {(owners) => (
          <Show
            when={owners().length > 0}
            fallback={<p class="field-hint">This project has no {props.kind.plural} yet.</p>}
          >
            <Select
              label={props.kind.noun}
              value={props.owner}
              options={owners().map((o) => ({ value: o.id, label: o.label }))}
              onChange={props.onOwner}
            />
          </Show>
        )}
      </Show>
    </div>
  );
}
