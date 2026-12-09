import { Show } from "solid-js";
import { Select } from "../../ui/Select";
import { type Choice, type Draft, draftProblem, usesSecrets } from "./draft";
import { PRESETS, presetHint, presetInfo } from "./presets";
import { SecretNames } from "./SecretNames";

const OPTIONS = [
  ...PRESETS.map((info) => ({ value: info.preset as Choice, label: info.label })),
  { value: "script" as Choice, label: "Script" },
  { value: "none" as Choice, label: "None" },
];

const SCRIPT_HINT =
  "A script you write decides each delivery. Create it on the Scripts tab once the feed exists. Until then the feed refuses every delivery.";
const NONE_HINT =
  "With no verifier, anyone who has the URL can post to the feed. Use it for senders that can't sign.";

/** The verifier picker the create dialog and the Setup tab share: a provider (or script, or none) and its secrets. */
export function VerifierFields(props: {
  draft: Draft;
  known: string[];
  onChange: (draft: Draft) => void;
}) {
  const info = () => presetInfo(props.draft.choice);
  const hint = () => {
    const provider = info();
    if (provider) return presetHint(provider);
    return props.draft.choice === "script" ? SCRIPT_HINT : NONE_HINT;
  };
  const pick = (choice: Choice) =>
    props.onChange({
      choice,
      secrets: usesSecrets(choice)
        ? props.draft.secrets.length > 0
          ? props.draft.secrets
          : [""]
        : [],
    });
  const problem = () =>
    props.draft.secrets.some((n) => n.trim() !== "") ? draftProblem(props.draft) : undefined;

  return (
    <>
      <label class="field">
        <span>verify deliveries as</span>
        <Select<Choice>
          label="Verifier"
          value={props.draft.choice}
          options={OPTIONS}
          onChange={pick}
        />
        <p class="field-hint">{hint()}</p>
      </label>
      <Show when={usesSecrets(props.draft.choice)}>
        <SecretNames
          names={props.draft.secrets}
          known={props.known}
          onChange={(secrets) => props.onChange({ ...props.draft, secrets })}
        />
        <Show when={problem()}>
          <p class="error" role="alert">
            {problem()}
          </p>
        </Show>
      </Show>
    </>
  );
}
