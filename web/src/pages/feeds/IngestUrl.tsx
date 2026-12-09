import { CopyField } from "../../ui/CopyField";
import { act } from "../../ui/submit";
import { type Feed, feedsApi } from "./api";
import { receivedAt } from "./model";

/** The URL a sender posts to, and the action that replaces its key. */
export function IngestUrl(props: { ws: string; p: string; feed: Feed; onChanged: () => void }) {
  const rotate = async () => {
    const done = await act({
      confirm: {
        title: "Rotate the key",
        body: "The feed gets a new ingest URL and the current one stops working at once. Senders that still post to it get a 404 until you give them the new URL.",
        action: "Rotate key",
        danger: true,
      },
      failed: "Couldn't rotate the key",
      success: "The ingest URL has a new key",
      run: () => feedsApi.rotateKey(props.ws, props.p, props.feed.id),
    });
    if (done) props.onChanged();
  };

  const rotatedWords = () => {
    const at = props.feed.key_rotated_at;
    return at
      ? `The key was last rotated ${receivedAt(at)}.`
      : "The key has not been rotated since the feed was created.";
  };

  return (
    <div class="block">
      <h2>Ingest URL</h2>
      <p class="fine">Give this URL to the sender. It takes POST requests only.</p>
      <div class="stack">
        <CopyField label="Ingest URL" value={props.feed.ingest_url} />
        <div class="row">
          <button type="button" class="danger" onClick={() => void rotate()}>
            Rotate key
          </button>
          <span class="fine">{rotatedWords()}</span>
        </div>
      </div>
    </div>
  );
}
