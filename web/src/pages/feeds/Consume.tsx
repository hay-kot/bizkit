import { CopyField } from "../../ui/CopyField";
import { consumeCommand } from "./model";

/** How to read the events back with an API token. */
export function Consume(props: { feedId: string; ws: string }) {
  const tokens = () => `/w/${encodeURIComponent(props.ws)}/settings?tab=tokens`;
  return (
    <div class="block stack">
      <h2>Read events with an API token</h2>
      <p>
        Create a token under <a href={tokens()}>Settings, API tokens</a>, then fetch the events.
        Pass the <code>next_cursor</code> of each answer as <code>after</code> to get the next page.
      </p>
      <CopyField
        label="curl command"
        value={consumeCommand(window.location.origin, props.feedId)}
      />
    </div>
  );
}
