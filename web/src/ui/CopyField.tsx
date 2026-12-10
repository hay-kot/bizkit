import { createSignal, onCleanup } from "solid-js";
import { CopyIcon, OkIcon } from "./icons";
import { toast } from "./toastStore";

/** A value to read and copy: a secret shown once, an endpoint, a snippet (`block`). The button says when it copied. */
export function CopyField(props: { value: string; label: string; block?: boolean }) {
  const [copied, setCopied] = createSignal(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(timer));

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(props.value);
      setCopied(true);
      clearTimeout(timer);
      timer = setTimeout(() => setCopied(false), 1500);
    } catch {
      toast("Couldn't copy", { body: "Select the value and copy it by hand.", tone: "error" });
    }
  };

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
      <button type="button" class="copy-button" onClick={copy}>
        {copied() ? <OkIcon aria-hidden="true" /> : <CopyIcon aria-hidden="true" />}
        {copied() ? "Copied" : "Copy"}
      </button>
    </div>
  );
}
