import { For, createUniqueId } from "solid-js";

/**
 * The names of the project secrets a verifier tries, one input per name. Each input suggests the project's
 * secrets and takes a name that doesn't exist yet. A second name is for rotation: add the new secret, move the
 * sender over, then remove the old name.
 */
export function SecretNames(props: {
  names: string[];
  known: string[];
  /** The usual name for the provider's secret, shown in an empty input. */
  placeholder: string;
  onChange: (names: string[]) => void;
}) {
  const listId = createUniqueId();
  const set = (at: number, value: string) =>
    props.onChange(props.names.map((name, i) => (i === at ? value : name)));
  const remove = (at: number) => props.onChange(props.names.filter((_, i) => i !== at));

  return (
    <fieldset class="settings-choice secret-names">
      <legend>secrets</legend>
      <datalist id={listId}>
        <For each={props.known}>{(name) => <option value={name} />}</For>
      </datalist>
      <For each={props.names} keyed={false}>
        {(name, at) => (
          <div class="row secret-row">
            <input
              list={listId}
              aria-label={`Secret ${at + 1}`}
              autocomplete="off"
              spellcheck={false}
              placeholder={props.placeholder}
              value={name()}
              onInput={(e) => set(at, e.currentTarget.value)}
            />
            <button
              type="button"
              class="quiet"
              disabled={props.names.length < 2}
              title={props.names.length < 2 ? "A provider needs at least one secret" : undefined}
              aria-label={`Remove secret ${at + 1}`}
              onClick={() => remove(at)}
            >
              Remove
            </button>
          </div>
        )}
      </For>
      <div>
        <button
          type="button"
          class="quiet outlined"
          onClick={() => props.onChange([...props.names, ""])}
        >
          Add another secret
        </button>
      </div>
      <p class="field-hint">
        {props.known.length > 0
          ? "Pick a project secret or type a name you will create on the Secrets page. "
          : "This project has no secrets yet. Type the name you will give it on the Secrets page. "}
        Add a second name to rotate a secret without a gap.
      </p>
    </fieldset>
  );
}
