import { Show, createSignal } from "solid-js";
import { Dialog } from "../../ui/Dialog";
import { Select } from "../../ui/Select";
import { createSubmit } from "../../ui/submit";
import { validSecretName } from "../secretName";
import { feedsApi } from "./api";

type Kind = "github" | "none";

/** The create dialog: a name and how deliveries are verified. GitHub needs the name of a project secret. */
export function CreateFeed(props: {
  ws: string;
  p: string;
  secretNames: string[];
  onDone: (id: string) => void;
  onCancel: () => void;
}) {
  const [name, setName] = createSignal("");
  const [kind, setKind] = createSignal<Kind>("github");
  const [secret, setSecret] = createSignal(props.secretNames[0] ?? "");
  const github = () => kind() === "github";

  const submit = createSubmit("Creating...", async () => {
    const verifier = github()
      ? { preset: "github" as const, secrets: [secret().trim()] }
      : { kind: "none" as const };
    const created = await feedsApi.create(props.ws, props.p, { name: name().trim(), verifier });
    props.onDone(created.id);
  });

  const valid = () => name().trim().length > 0 && (!github() || validSecretName(secret().trim()));

  return (
    <Dialog
      title="New feed"
      primary="Create feed"
      working={submit.working() ?? ""}
      error={submit.error() ?? ""}
      disabled={!valid()}
      onPrimary={() => void submit.run()}
      onCancel={props.onCancel}
    >
      <label class="field">
        <span>name</span>
        <input
          autofocus
          maxlength="120"
          autocomplete="off"
          value={name()}
          onInput={(e) => setName(e.currentTarget.value)}
        />
      </label>
      <label class="field">
        <span>verify deliveries as</span>
        <Select<Kind>
          label="Verifier"
          value={kind()}
          options={[
            { value: "github", label: "GitHub" },
            { value: "none", label: "None" },
          ]}
          onChange={setKind}
        />
        <Show when={!github()}>
          <p class="field-hint">
            With no verifier, anyone who has the URL can post to the feed. Use it for senders that
            can't sign.
          </p>
        </Show>
      </label>
      <Show when={github()}>
        <label class="field">
          <span>secret</span>
          <Show
            when={props.secretNames.length > 0}
            fallback={
              <input
                aria-label="Secret"
                autocomplete="off"
                spellcheck={false}
                value={secret()}
                onInput={(e) => setSecret(e.currentTarget.value)}
              />
            }
          >
            <Select
              label="Secret"
              value={secret()}
              options={props.secretNames.map((n) => ({ value: n, label: n }))}
              onChange={setSecret}
            />
          </Show>
          <p class="field-hint">
            <Show
              when={props.secretNames.length > 0}
              fallback="This project has no secrets yet. Add the webhook secret on the Secrets page, then enter its name here."
            >
              The project secret that holds the webhook secret you gave GitHub.
            </Show>
          </p>
        </label>
      </Show>
    </Dialog>
  );
}
