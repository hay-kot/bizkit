import { api } from "../../api";
import { createLoad } from "../../load";
import type { Feed } from "./api";
import { IngestUrl } from "./IngestUrl";
import { MirroredSources } from "./MirroredSources";
import { TestVerify } from "./TestVerify";
import { VerifierBlock } from "./VerifierBlock";

/** Where to point the sender, how deliveries are checked, and a box to try the check. */
export function Setup(props: { ws: string; p: string; feed: Feed; onChanged: () => void }) {
  const secrets = createLoad(
    () => `${props.ws}/${props.p}`,
    async () => (await api.secrets(props.ws, props.p)).items.map((s) => s.name),
  );
  return (
    <>
      <IngestUrl ws={props.ws} p={props.p} feed={props.feed} onChanged={props.onChanged} />
      <VerifierBlock
        ws={props.ws}
        p={props.p}
        feed={props.feed}
        secretNames={secrets.data() ?? []}
        onChanged={props.onChanged}
      />
      <TestVerify ws={props.ws} p={props.p} feedId={props.feed.id} />
      <MirroredSources ws={props.ws} p={props.p} feedId={props.feed.id} />
    </>
  );
}
