import { Show } from "solid-js";
import { account } from "../session";
import { EmptyState } from "../ui/EmptyState";
import { Page } from "../ui/Page";

export default function Account() {
  return (
    <Page title="Account">
      <Show when={account()}>{(who) => <p>Signed in as {who().email}.</p>}</Show>
      <EmptyState title="Sessions are not here yet">
        Your profile and the devices you are signed in on will be listed here.
      </EmptyState>
    </Page>
  );
}
