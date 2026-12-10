import { createEffect } from "solid-js";
import { navFor, navHref } from "../modules";
import { projectToOpen } from "../lastModel";
import { last, loadProjects, projectsOf, roleIn } from "../session";
import { navigate } from "../router";
import { here } from "../shell/where";
import { PageSkeleton } from "../ui/Skeleton";
import { EmptyState } from "../ui/EmptyState";
import { Page } from "../ui/Page";
import { Show } from "solid-js";

/** `/w/:ws` has no content of its own: it lands on the last project's first page, or on Projects when there is none. */
export default function WorkspaceHome() {
  const ws = () => here().ws;
  createEffect(
    () => ws(),
    (id) => {
      if (!id || !roleIn(id)) return;
      const known = projectsOf(id);
      void (known ? Promise.resolve(known) : loadProjects(id)).then(
        (items) => {
          const project = projectToOpen(last(), id, items);
          const first = navFor("project")[0];
          const to = project && first ? navHref(first, { ws: id, p: project }) : undefined;
          navigate(to ?? `/w/${encodeURIComponent(id)}/projects`, { replace: true });
        },
        () => navigate(`/w/${encodeURIComponent(id)}/projects`, { replace: true }),
      );
    },
  );
  return (
    <Show
      when={roleIn(ws())}
      fallback={
        <Page title="Workspace not found">
          <EmptyState title="You are not a member of this workspace">
            The link may be old, or you may have been removed.
          </EmptyState>
        </Page>
      }
    >
      <PageSkeleton />
    </Show>
  );
}
