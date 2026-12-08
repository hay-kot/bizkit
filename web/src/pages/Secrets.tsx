import { EmptyState } from "../ui/EmptyState";
import { Page } from "../ui/Page";

export default function Secrets() {
  return (
    <Page title="Secrets">
      <EmptyState title="No secrets yet">
        The project's secret names will be listed here. Values are never shown.
      </EmptyState>
    </Page>
  );
}
