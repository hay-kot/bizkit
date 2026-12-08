import { EmptyState } from "../ui/EmptyState";
import { Page } from "../ui/Page";

export default function Invite() {
  return (
    <Page title="Invitation">
      <EmptyState title="Invitations are not open yet">
        This link will show the workspace that invited you and let you accept.
      </EmptyState>
    </Page>
  );
}
