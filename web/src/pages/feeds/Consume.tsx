import { CopyField } from "../../ui/CopyField";
import { MCP_TOOL, consumeLoop, mcpArguments, mcpConfig } from "./model";

/** How to read the events back with an API token: a shell loop, or an agent over MCP. */
export function Consume(props: { feedId: string; ws: string; p: string }) {
  const tokens = () => `/w/${encodeURIComponent(props.ws)}/settings?tab=tokens`;
  const origin = () => window.location.origin;
  return (
    <>
      <div class="block">
        <h2>Read with curl</h2>
        <p class="fine">
          Create a token under <a href={tokens()}>Settings, API tokens</a>. A read token is enough.
          Put it in <code>BIZKIT_TOKEN</code> and run the loop. Each read waits up to 25 seconds for
          a new event, prints the events as JSON lines and carries <code>next_cursor</code> into the
          next read. Reading never moves a cursor on the server, so a loop that stops can start
          again from the last <code>next_cursor</code> it saw. An answer of 410 means events past
          that cursor were pruned.
        </p>
        <CopyField block label="curl loop" value={consumeLoop(origin(), props.feedId)} />
      </div>
      <div class="block">
        <h2>Read from an agent over MCP</h2>
        <p class="fine">
          The server speaks MCP at <code>/mcp</code> and takes the same API tokens as a bearer
          header. The token names the workspace. Add the server to the agent's config, then have the
          agent call the <code>{MCP_TOOL}</code> tool. A read holds for 10 seconds at most here, as
          agent clients time out sooner than a script.
        </p>
        <div class="stack">
          <CopyField block label="MCP client config" value={mcpConfig(origin())} />
          <p class="fine">
            Arguments for <code>{MCP_TOOL}</code> on this feed. Pass the last
            <code>next_cursor</code> as <code>after</code> on each call.
          </p>
          <CopyField block label="Tool arguments" value={mcpArguments(props.p, props.feedId)} />
        </div>
      </div>
    </>
  );
}
