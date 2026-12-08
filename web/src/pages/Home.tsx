import { EmptyState } from "../ui/EmptyState";
import { Page } from "../ui/Page";

export default function Home() {
  return (
    <Page title="Workspaces">
      <EmptyState title="No workspaces yet">
        Your workspaces will be listed here, with a way to create one.
      </EmptyState>
    </Page>
  );
}
