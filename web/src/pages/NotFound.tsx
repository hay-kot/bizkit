import { follow } from "../router";
import { EmptyState } from "../ui/EmptyState";
import { Page } from "../ui/Page";

export default function NotFound() {
  return (
    <Page title="Page not found">
      <EmptyState
        title="There is nothing at this address"
        action={
          <a class="primary with-mark" href="/" onClick={(e) => follow(e, "/")}>
            Go to your workspaces
          </a>
        }
      >
        The link may be old, or the page may have moved.
      </EmptyState>
    </Page>
  );
}
