import type { Feed } from "./api";

/** The Create option of the mirror picker, which no feed ID can equal. */
export const NEW_FEED = "new";

const SUFFIX = " submissions";
const MAX_NAME = 120;

/** The name of the feed made for a form: "Contact submissions", cut so it fits the server's name limit. */
export function mirrorFeedName(formName: string): string {
  return `${formName.trim().slice(0, MAX_NAME - SUFFIX.length)}${SUFFIX}`;
}

/** The feeds the form can still be mirrored into, by name, then the option that makes a new one. */
export function mirrorChoices(
  feeds: readonly Feed[],
  mirroring: readonly string[],
): { value: string; label: string }[] {
  return [
    ...feeds
      .filter((feed) => !mirroring.includes(feed.id))
      .map((feed) => ({ value: feed.id, label: feed.name })),
    { value: NEW_FEED, label: "Create a feed for this form" },
  ];
}

/** Where a source lives in the app, for the kinds the app has a page for. */
export function sourceHref(
  kind: string,
  id: string,
  at: { ws: string; p: string },
): string | undefined {
  if (kind !== "forms.form") return undefined;
  return `/w/${encodeURIComponent(at.ws)}/p/${encodeURIComponent(at.p)}/forms/${encodeURIComponent(id)}`;
}
