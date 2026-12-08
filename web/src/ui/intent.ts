import { createEffect } from "solid-js";
import { location, navigate } from "../router";
import { withoutParam } from "./intentModel";

/**
 * A palette action such as "New project" links to the list page with `?new=1`. The page calls this with what
 * opens its create dialog: it runs once for the link, and the param leaves the URL so a reload doesn't reopen it.
 */
export function useCreateIntent(open: () => void) {
  createEffect(
    () => location().query.get("new"),
    (flag) => {
      if (flag !== "1") return;
      open();
      navigate(withoutParam(location().path, location().query, "new"), { replace: true });
    },
  );
}
