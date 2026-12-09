import { Select } from "../../ui/Select";
import { type EventIdDraft, eventIdValid } from "./limits";

type Kind = EventIdDraft["kind"];

/**
 * Where the sender puts its own ID for a delivery. A repeat of an ID is stored once. The server can set a source
 * but not clear one, so "Not set" is only offered while the feed has none.
 */
export function EventIdField(props: {
  draft: EventIdDraft;
  canClear: boolean;
  onChange: (draft: EventIdDraft) => void;
}) {
  const options = () => [
    ...(props.canClear ? [{ value: "none" as Kind, label: "Not set" }] : []),
    { value: "header" as Kind, label: "A header" },
    { value: "pointer" as Kind, label: "A JSON pointer into the body" },
  ];
  const none = () => props.draft.kind === "none";
  return (
    <div class="stack-tight">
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
          {props.canClear ? "" : " The source can be changed here but not cleared."}
        </p>
      </label>
    </div>
  );
}
