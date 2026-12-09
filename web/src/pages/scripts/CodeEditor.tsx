import { Show, createEffect, createSignal, onCleanup, onSettled } from "solid-js";
import type { SourceEditor } from "./codeMirror";

/**
 * The script source box. A plain textarea shows first and stays when the editor chunk fails to load; once
 * CodeMirror arrives it takes the textarea's place with the same label and text.
 */
export function CodeEditor(props: {
  label: string;
  value: string;
  onInput: (text: string) => void;
}) {
  const [editor, setEditor] = createSignal<SourceEditor | undefined>(undefined);
  let host!: HTMLDivElement;
  let box: HTMLTextAreaElement | undefined;
  let gone = false;

  onSettled(() => {
    import("./codeMirror").then(
      ({ mountSourceEditor }) => {
        if (gone) return;
        const hadFocus = document.activeElement === box;
        const mounted = mountSourceEditor(host, {
          doc: props.value,
          label: props.label,
          onChange: props.onInput,
        });
        if (hadFocus) mounted.focus();
        setEditor(() => mounted);
      },
      () => undefined,
    );
  });
  onCleanup(() => {
    gone = true;
    editor()?.destroy();
  });

  createEffect(
    () => [props.value, editor()] as const,
    ([text, mounted]) => mounted?.set(text),
  );

  return (
    <>
      <Show when={!editor()}>
        <textarea
          ref={(el) => (box = el)}
          class="code-input"
          aria-label={props.label}
          spellcheck={false}
          autocomplete="off"
          value={props.value}
          onInput={(e) => props.onInput(e.currentTarget.value)}
        />
      </Show>
      <div class="code-editor" data-ready={editor() ? "" : undefined} ref={(el) => (host = el)} />
    </>
  );
}
