import { createCopy } from "./copy";
import { CopyIcon, OkIcon } from "./icons";

/** A value to read and copy: a secret shown once, an endpoint, a snippet (`block`). The button says when it copied. */
export function CopyField(props: { value: string; label: string; block?: boolean }) {
  const { copied, copy } = createCopy(() => props.value);

  return (
    <div class={{ "copy-field": true, "is-block": !!props.block }}>
      {props.block ? (
        <pre aria-label={props.label} tabindex="0">
          <code>{props.value}</code>
        </pre>
      ) : (
        <code aria-label={props.label} tabindex="0">
          {props.value}
        </code>
      )}
      <button type="button" class="copy-button" onClick={() => void copy()}>
        {copied() ? <OkIcon aria-hidden="true" /> : <CopyIcon aria-hidden="true" />}
        {copied() ? "Copied" : "Copy"}
      </button>
    </div>
  );
}
