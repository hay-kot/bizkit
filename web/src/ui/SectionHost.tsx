import { Loading, dynamicComponent } from "solid-js";
import type { EntitySection, EntitySectionProps } from "../modules/types";
import { Skeleton } from "./Skeleton";

/** Mounts a section another module adds to an entity page. Its code loads on first use. */
export function SectionHost(props: { section: EntitySection } & EntitySectionProps) {
  const Body = dynamicComponent(() => props.section.component().then((loaded) => loaded.default));
  return (
    <Loading fallback={<Skeleton lines={4} />}>
      <Body ws={props.ws} project={props.project} kind={props.kind} entityId={props.entityId} />
    </Loading>
  );
}
