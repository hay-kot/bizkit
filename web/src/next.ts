/**
 * Where to go after sign-in: the `?next=` the sign-in page was opened with. Only a path of this app, never
 * another origin (`//host`, `/\host`), so the parameter cannot send anyone off the site.
 */
export function safeNext(next: string | null | undefined): string {
  if (!next || !next.startsWith("/") || next.startsWith("//") || next.startsWith("/\\")) return "/";
  return next;
}

/** The sign-in page for a person who asked for `path`; it comes back after sign-in. `/` and the sign-in page itself need no way back. */
export function signInHref(path: string, search = ""): string {
  const back = path + search;
  if (back === "/" || path === "/sign-in" || path.startsWith("/sign-in/")) return "/sign-in";
  return `/sign-in?next=${encodeURIComponent(back)}`;
}

/** The server's start of Google sign-in, carrying the page to return to. */
export function googleStartHref(next: string): string {
  return next === "/"
    ? "/auth/google/start"
    : `/auth/google/start?next=${encodeURIComponent(next)}`;
}
