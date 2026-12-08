import { EmptyState } from "../ui/EmptyState";
import { Page } from "../ui/Page";

export default function Projects() {
  return (
    <Page title="Projects">
      <EmptyState title="No projects yet">
        The workspace's projects will be listed here, with a way to create one.
      </EmptyState>
    </Page>
  );
}
