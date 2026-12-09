import { Select } from "../../ui/Select";
import { type EventIdDraft, eventIdValid } from "./limits";

type Kind = EventIdDraft["kind"];

/**
 * Where the sender puts its own ID for a delivery. A repeat of an ID is stored once; "Not set" stores every
 * delivery.
 */
export function EventIdField(props: {
  draft: EventIdDraft;
  onChange: (draft: EventIdDraft) => void;
}) {
  const options = () => [
    { value: "none" as Kind, label: "Not set" },
    { value: "header" as Kind, label: "A header" },
    { value: "pointer" as Kind, label: "A JSON pointer into the body" },
  ];
  const none = () => props.draft.kind === "none";
  return (
    <div class="stack">
      <label class="field">
        <span>event ID from</span>
        <Select<Kind>
          label="Event ID source"
          value={props.draft.kind}
          options={options()}
          onChange={(kind) => props.onChange({ ...props.draft, kind })}
        />
      </label>
      <label class="field" title={none() ? "Pick a header or a JSON pointer first" : undefined}>
        <span>header name or pointer</span>
        <input
          autocomplete="off"
          spellcheck={false}
          disabled={none()}
          placeholder={props.draft.kind === "pointer" ? "/id" : "X-Delivery-Id"}
          aria-invalid={eventIdValid(props.draft) ? undefined : "true"}
          value={props.draft.value}
          onInput={(e) => props.onChange({ ...props.draft, value: e.currentTarget.value })}
        />
        <p class="field-hint">
          A delivery whose ID the feed already holds answers 200 and is not stored again.
        </p>
      </label>
    </div>
  );
}
