import { Show, createSignal } from "solid-js";
import { Switch } from "../../ui/Switch";
import { act, createSubmit } from "../../ui/submit";
import { type Feed, feedsApi } from "./api";

/** Rename, turn the URL on or off, and delete. */
export function FeedSettings(props: {
  ws: string;
  p: string;
  feed: Feed;
  onSaved: () => void;
  onDeleted: () => void;
}) {
  const [name, setName] = createSignal(props.feed.name);
  const [enabled, setEnabled] = createSignal(props.feed.enabled);
  const dirty = () => name().trim() !== props.feed.name || enabled() !== props.feed.enabled;

  const save = createSubmit("Saving...", async () => {
    await feedsApi.update(props.ws, props.p, props.feed.id, {
      name: name().trim(),
      enabled: enabled(),
    });
    props.onSaved();
  });

  const remove = async () => {
    const done = await act({
      confirm: {
        title: "Delete feed",
        body: `${props.feed.name} and its events will be deleted. Senders that post to its URL get an error.`,
        action: "Delete feed",
        danger: true,
      },
      failed: "Couldn't delete the feed",
      success: `Deleted ${props.feed.name}`,
      run: () => feedsApi.remove(props.ws, props.p, props.feed.id),
    });
    if (done) props.onDeleted();
  };

  return (
    <div class="block stack">
      <label class="field">
        <span>name</span>
        <input
          maxlength="120"
          autocomplete="off"
          value={name()}
          onInput={(e) => setName(e.currentTarget.value)}
        />
      </label>
      <Switch label="Enabled" checked={enabled()} onChange={setEnabled} />
      <Show when={save.error()}>
        <p class="error" role="alert">
          {save.error()}
        </p>
      </Show>
      <div class="button-row">
        <button type="button" class="danger" onClick={() => void remove()}>
          Delete feed
        </button>
        <button
          type="button"
          class="primary"
          disabled={!dirty() || name().trim().length === 0 || !!save.working()}
          onClick={() => void save.run()}
        >
          {save.working() ?? "Save"}
        </button>
      </div>
    </div>
  );
}
