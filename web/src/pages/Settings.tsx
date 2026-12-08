import { EmptyState } from "../ui/EmptyState";
import { Page } from "../ui/Page";

export default function Settings() {
  return (
    <Page title="Settings">
      <EmptyState title="Settings are not here yet">
        Members, invitations, API tokens and features will be managed here.
      </EmptyState>
    </Page>
  );
}
