import type { Form } from "../../api";
import { CopyField } from "../../ui/CopyField";
import { absoluteEndpoint, embedSnippet } from "./model";

/** Where the form takes posts and the HTML to put on a page. */
export function Embed(props: { form: Form }) {
  const endpoint = () => absoluteEndpoint(props.form.endpoint, window.location.origin);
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
            Paste this where the form should show. The hidden _gotcha field catches bots: a post
            that fills it is stored as spam.
          </p>
        </div>
        <CopyField block label="HTML snippet" value={embedSnippet(endpoint())} />
      </div>
    </div>
  );
}
