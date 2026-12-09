import { Show } from "solid-js";
import type { Form } from "../../api";
import { CopyField } from "../../ui/CopyField";
import { embedSnippet } from "./snippet";
import { absoluteEndpoint } from "./model";

/** Where the form takes posts and the HTML to put on a page. */
export function Embed(props: { form: Form }) {
  const origin = () => window.location.origin;
  const endpoint = () => absoluteEndpoint(props.form.endpoint, origin());
  const challenge = () => props.form.bot_check === "challenge";
  const snippet = () =>
    embedSnippet(endpoint(), {
      fields: props.form.fields,
      ...(challenge()
        ? { challengeUrl: absoluteEndpoint(props.form.challenge_url, origin()) }
        : {}),
    });
  return (
    <div class="block">
      <div class="stack">
        <div class="stack-tight">
          <h2>Endpoint</h2>
          <p class="field-hint">
            Post urlencoded fields or JSON here. A browser post gets a redirect, a JSON post gets a
            201.
          </p>
        </div>
        <CopyField label="Endpoint" value={endpoint()} />
        <div class="stack-tight">
          <h2>HTML</h2>
          <p class="field-hint">
            Paste this where the form should show.{" "}
            {props.form.fields.length > 0
              ? "It has an input for each field on the Fields tab."
              : "The form has no fields yet, so this shows three common ones. Add fields on the Fields tab."}{" "}
            The hidden _gotcha field catches bots: a post that fills it is stored as spam.
          </p>
          <Show when={challenge()}>
            <p class="field-hint">
              Challenge mode: the ALTCHA widget runs a small proof of work in the visitor's browser.
              Its script loads from the ALTCHA CDN on the page that embeds the form.
            </p>
          </Show>
        </div>
        <CopyField block label="HTML snippet" value={snippet()} />
      </div>
    </div>
  );
}
