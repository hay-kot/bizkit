import { EmptyState } from "../ui/EmptyState";
import { Page } from "../ui/Page";

/** What a module's page shows while an admin has the module turned off in this workspace. */
export default function FeatureOff() {
  return (
    <Page title="This module is off">
      <EmptyState title="This module is turned off in this workspace">
        An admin can turn it on in Settings, under Features. Its data is kept while it is off.
      </EmptyState>
    </Page>
  );
}
