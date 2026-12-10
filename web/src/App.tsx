import { Loading, Show, createEffect, createMemo, onSettled } from "solid-js";
import { dynamicComponent } from "solid-js";
import { modules, resolve } from "./modules";
import { safeNext, signInHref } from "./next";
import FeatureOff from "./pages/FeatureOff";
import NotFound from "./pages/NotFound";
import { location, navigate } from "./router";
import { account, featureOn, featuresKnown, last, loadAccount, remember } from "./session";
import { Palette, isPaletteKey, setPaletteOpen } from "./shell/Palette";
import { Sidebar, SidebarFrame } from "./shell/Sidebar";
import { TopRow } from "./shell/TopRow";
import { Brand } from "./shell/parts";
import { PageSkeleton } from "./ui/Skeleton";
import { ConfirmHost } from "./ui/Confirm";
import { Toaster } from "./ui/Toast";

const SIGN_IN = "/sign-in";

/** True when the URL names a page of a module that the workspace has turned off. */
const moduleOff = createMemo(() => {
  const found = resolve(location().path);
  const feature = modules.find((module) => module.name === found?.module)?.feature;
  const ws = found?.params["ws"];
  return !!feature && featuresKnown(ws) && !featureOn(ws, feature);
});

/** The page the URL names: its code loads on first use, and an unknown path gets the not-found page. */
const Page = dynamicComponent(() => {
  if (moduleOff()) return FeatureOff;
  const found = resolve(location().path);
  return found ? found.route.component().then((loaded) => loaded.default) : NotFound;
});

export function App() {
  void loadAccount(resolve(location().path)?.params["ws"] ?? last().ws);

  // Signed-out people land on the sign-in page, with the page they asked for kept; signed-in people never see it.
  createEffect(
    () => [account(), location()] as const,
    ([who, at]) => {
      if (who === undefined) return;
      const open = resolve(at.path)?.route.public === true;
      if (who === null && !open) {
        navigate(signInHref(at.path, window.location.search), { replace: true });
      } else if (who && at.path === SIGN_IN) {
        navigate(safeNext(at.query.get("next")), { replace: true });
      }
    },
  );

  createEffect(
    () => resolve(location().path)?.params,
    (params) => remember(params?.["ws"], params?.["p"]),
  );

  onSettled(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!isPaletteKey(event) || !account()) return;
      event.preventDefault();
      setPaletteOpen(true);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  // Until the first GET /me answers, and while a signed-out person is on their way to sign-in, the page is
  // a skeleton: the shell never flashes the wrong page.
  const ready = () => {
    const who = account();
    return who !== undefined && (who !== null || resolve(location().path)?.route.public === true);
  };

  return (
    <div class="shell">
      <Show when={account()}>
        <Sidebar />
      </Show>
      <Show when={account() === undefined}>
        <SidebarFrame />
      </Show>
      <div class="stage">
        <Show when={account()}>
          <TopRow />
        </Show>
        <Show when={account() === null}>
          <div class="brand-row">
            <Brand />
          </div>
        </Show>
        <Loading fallback={<PageSkeleton />}>{ready() ? <Page /> : <PageSkeleton />}</Loading>
      </div>
      <Palette />
      <ConfirmHost />
      <Toaster />
    </div>
  );
}
