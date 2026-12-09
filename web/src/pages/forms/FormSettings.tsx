import { Show, createSignal } from "solid-js";
import { type BotCheck, type Form, api } from "../../api";
import { Switch } from "../../ui/Switch";
import { act, createSubmit } from "../../ui/submit";
import { fillMs, fillSeconds, validFillSeconds, validRedirect } from "./model";

/** Name, bot check, redirect, on/off and delete. */
export function FormSettings(props: {
  ws: string;
  p: string;
  form: Form;
  onSaved: () => void;
  onDeleted: () => void;
}) {
  const [name, setName] = createSignal(props.form.name);
  const [redirect, setRedirect] = createSignal(props.form.redirect_url ?? "");
  const [enabled, setEnabled] = createSignal(props.form.enabled);
  const [botCheck, setBotCheck] = createSignal<BotCheck>(props.form.bot_check);
  const [fill, setFill] = createSignal(fillSeconds(props.form.min_fill_ms));
  const challenge = () => botCheck() === "challenge";

  const dirty = () =>
    name() !== props.form.name ||
    redirect().trim() !== (props.form.redirect_url ?? "") ||
    enabled() !== props.form.enabled ||
    botCheck() !== props.form.bot_check ||
    (challenge() && fillMs(fill()) !== props.form.min_fill_ms);
  const valid = () =>
    name().trim().length > 0 &&
    validRedirect(redirect()) &&
    (!challenge() || validFillSeconds(fill()));

  const save = createSubmit("Saving...", async () => {
    await api.updateForm(props.ws, props.p, props.form.id, {
      name: name().trim(),
      redirect_url: redirect().trim(),
      enabled: enabled(),
      bot_check: botCheck(),
      ...(challenge() ? { min_fill_ms: fillMs(fill()) } : {}),
    });
    props.onSaved();
  });

  const remove = async () => {
    const done = await act({
      confirm: {
        title: "Delete form",
        body: `${props.form.name} and its submissions will be deleted. Pages that post to it get a 404. This can't be undone.`,
        action: "Delete form",
        danger: true,
      },
      failed: "Couldn't delete the form",
      success: `Deleted ${props.form.name}`,
      run: () => api.deleteForm(props.ws, props.p, props.form.id),
    });
    if (done) props.onDeleted();
  };

  return (
    <>
      <div class="block">
        <h2>Settings</h2>
        <div class="stack form-column">
          <label class="field">
            <span>name</span>
            <input
              maxlength="120"
              autocomplete="off"
              value={name()}
              onInput={(e) => setName(e.currentTarget.value)}
            />
          </label>
          <label class="field">
            <span>redirect URL</span>
            <input
              type="url"
              autocomplete="off"
              placeholder="https://example.com/thanks"
              value={redirect()}
              onInput={(e) => setRedirect(e.currentTarget.value)}
            />
            <p class="field-hint">
              Where a browser goes after a post. Empty shows a thank-you page.
            </p>
          </label>
          <fieldset class="settings-choice">
            <legend>bot check</legend>
            <label class="radio-row">
              <input
                type="radio"
                name="bot-check"
                value="honeypot"
                checked={botCheck() === "honeypot"}
                onChange={() => setBotCheck("honeypot")}
              />
              <div>
                <span class="setting-name">Honeypot</span>
                <p class="field-hint">
                  A hidden field only bots fill. No script runs on your page. It stops simple bots.
                </p>
              </div>
            </label>
            <label class="radio-row">
              <input
                type="radio"
                name="bot-check"
                value="challenge"
                checked={botCheck() === "challenge"}
                onChange={() => setBotCheck("challenge")}
              />
              <div>
                <span class="setting-name">Challenge</span>
                <p class="field-hint">
                  The honeypot plus an ALTCHA proof of work the visitor's browser solves. It needs
                  the widget script on your page and stops more bots.
                </p>
              </div>
            </label>
          </fieldset>
          <label
            class="field"
            title={challenge() ? undefined : "Only challenge mode checks the fill time"}
          >
            <span>minimum fill time (seconds)</span>
            <input
              inputmode="decimal"
              autocomplete="off"
              disabled={!challenge()}
              value={fill()}
              onInput={(e) => setFill(e.currentTarget.value)}
            />
            <p class="field-hint">
              Challenge mode only. A post that comes sooner than this after the challenge loaded is
              stored as spam. Use 0 to turn it off, up to 600.
            </p>
          </label>
          <Switch label="Enabled" checked={enabled()} onChange={setEnabled} />
          <Show when={save.error()}>
            <p class="error" role="alert">
              {save.error()}
            </p>
          </Show>
          <div class="row">
            <button
              type="button"
              class="primary"
              disabled={!dirty() || !valid() || !!save.working()}
              onClick={() => void save.run()}
            >
              {save.working() ?? "Save"}
            </button>
          </div>
        </div>
      </div>
      <div class="block">
        <h2>Delete form</h2>
        <p class="fine">Removes the form with its submissions and scripts.</p>
        <button type="button" class="danger" onClick={() => void remove()}>
          Delete form
        </button>
      </div>
    </>
  );
}
