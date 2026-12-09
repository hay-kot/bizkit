import { Switch } from "../../ui/Switch";
import { type Limit, inRange } from "./limits";

/**
 * A limit with a "keep all" state: the switch turns the limit off, and the number box stays in place, disabled
 * with the reason, so the form never changes shape. Turning the limit on starts from `suggested`.
 */
export function LimitField(props: {
  label: string;
  keepLabel: string;
  hint: string;
  max: number;
  suggested: string;
  limit: Limit;
  onChange: (limit: Limit) => void;
}) {
  const bad = () => !props.limit.keepAll && !inRange(props.limit.value, props.max);
  return (
    <div class="stack">
      <Switch
        label={props.keepLabel}
        checked={props.limit.keepAll}
        onChange={(keepAll) =>
          props.onChange({
            keepAll,
            value: keepAll || props.limit.value !== "" ? props.limit.value : props.suggested,
          })
        }
      />
      <label class="field" title={props.limit.keepAll ? `${props.keepLabel} is on` : undefined}>
        <span>{props.label}</span>
        <input
          inputmode="numeric"
          autocomplete="off"
          disabled={props.limit.keepAll}
          placeholder={props.limit.keepAll ? "Keep all" : undefined}
          aria-invalid={bad() ? "true" : undefined}
          value={props.limit.value}
          onInput={(e) => props.onChange({ keepAll: false, value: e.currentTarget.value })}
        />
        <p class="field-hint">{props.hint}</p>
      </label>
    </div>
  );
}
