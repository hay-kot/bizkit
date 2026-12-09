import { Show, createSignal } from "solid-js";
import { Switch } from "../../ui/Switch";
import { act, createSubmit } from "../../ui/submit";
import { type Feed, feedsApi } from "./api";
import { EventIdField } from "./EventIdField";
import { LimitField } from "./LimitField";
import {
  MAX_BODY_BYTES,
  MAX_RETENTION_COUNT,
  MAX_RETENTION_DAYS,
  eventIdBody,
  eventIdOf,
  eventIdValid,
  inRange,
  limitBody,
  limitOf,
  limitValid,
  sameEventId,
  sameLimit,
  wholeNumber,
} from "./limits";

/** Name, on/off, how long events are kept, the body limit and the event ID source; then delete. */
export function FeedSettings(props: {
  ws: string;
  p: string;
  feed: Feed;
  onSaved: () => void;
  onDeleted: () => void;
}) {
  const stored = () => ({
    days: limitOf(props.feed.retention_days),
    count: limitOf(props.feed.retention_count),
    eventId: eventIdOf(props.feed.event_id_from),
  });
  const [name, setName] = createSignal(props.feed.name);
  const [enabled, setEnabled] = createSignal(props.feed.enabled);
  const [days, setDays] = createSignal(stored().days);
  const [count, setCount] = createSignal(stored().count);
  const [maxBody, setMaxBody] = createSignal(String(props.feed.max_body_bytes));
  const [eventId, setEventId] = createSignal(stored().eventId);

  const dirty = () =>
    name().trim() !== props.feed.name ||
    enabled() !== props.feed.enabled ||
    !sameLimit(days(), stored().days) ||
    !sameLimit(count(), stored().count) ||
    wholeNumber(maxBody()) !== props.feed.max_body_bytes ||
    !sameEventId(eventId(), stored().eventId);
  const valid = () =>
    name().trim().length > 0 &&
    limitValid(days(), MAX_RETENTION_DAYS) &&
    limitValid(count(), MAX_RETENTION_COUNT) &&
    inRange(maxBody(), MAX_BODY_BYTES) &&
    eventIdValid(eventId());

  const save = createSubmit("Saving...", async () => {
    const source = eventIdBody(eventId());
    await feedsApi.update(props.ws, props.p, props.feed.id, {
      name: name().trim(),
      enabled: enabled(),
      retention_days: limitBody(days()),
      retention_count: limitBody(count()),
      max_body_bytes: wholeNumber(maxBody()),
      ...(source ? { event_id_from: source } : {}),
    });
    props.onSaved();
  });

  const remove = async () => {
    const done = await act({
      confirm: {
        title: "Delete feed",
        body: `${props.feed.name} and its events will be deleted. Senders that post to its URL get an error. This can't be undone.`,
        action: "Delete feed",
        danger: true,
      },
      failed: "Couldn't delete the feed",
      success: `Deleted ${props.feed.name}`,
      run: () => feedsApi.remove(props.ws, props.p, props.feed.id),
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
          <Switch label="Enabled" checked={enabled()} onChange={setEnabled} />
          <LimitField
            label="delete events older than (days)"
            keepLabel="Keep events of any age"
            hint="1 to 365. Older events are deleted within ten minutes."
            max={MAX_RETENTION_DAYS}
            suggested="30"
            limit={days()}
            onChange={setDays}
          />
          <LimitField
            label="keep at most (events)"
            keepLabel="Keep any number of events"
            hint="1 to 1,000,000. Past this the oldest events are deleted as new ones arrive."
            max={MAX_RETENTION_COUNT}
            suggested="10000"
            limit={count()}
            onChange={setCount}
          />
          <label class="field">
            <span>largest delivery (bytes)</span>
            <input
              inputmode="numeric"
              autocomplete="off"
              aria-invalid={inRange(maxBody(), MAX_BODY_BYTES) ? undefined : "true"}
              value={maxBody()}
              onInput={(e) => setMaxBody(e.currentTarget.value)}
            />
            <p class="field-hint">
              1 to 8,388,608 (8 MiB). A larger delivery is refused with a 413.
            </p>
          </label>
          <EventIdField
            draft={eventId()}
            canClear={stored().eventId.kind === "none"}
            onChange={setEventId}
          />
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
        <h2>Delete feed</h2>
        <p class="fine">Removes the feed with its events and scripts.</p>
        <button type="button" class="danger" onClick={() => void remove()}>
          Delete feed
        </button>
      </div>
    </>
  );
}
