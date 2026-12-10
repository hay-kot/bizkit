import { For, Show, createMemo, createSignal } from "solid-js";
import { paletteRows } from "../modules";
import { navigate } from "../router";
import { Dialog } from "../ui/Dialog";
import { filterRows, moveActive } from "./paletteModel";
import { featureOn, projectsOf } from "../session";
import { isAdmin, targets } from "./where";

const [open, setOpen] = createSignal(false);

export { open as paletteOpen, setOpen as setPaletteOpen };

/** Whether a key event is the palette shortcut: Cmd+K, or Ctrl+K off macOS. */
export function isPaletteKey(event: KeyboardEvent): boolean {
  return (event.metaKey || event.ctrlKey) && !event.altKey && event.key.toLowerCase() === "k";
}

/** The command palette: a search field over the module nav links and palette rows. Enter goes to the row. */
export function Palette() {
  return (
    <Show when={open()}>
      <PaletteDialog />
    </Show>
  );
}

function PaletteDialog() {
  const [query, setQuery] = createSignal("");
  const [active, setActive] = createSignal(0);
  const rows = createMemo(() => {
    const params = targets();
    const on = (name: string) => featureOn(params.ws, name);
    return filterRows(
      paletteRows(
        {
          ...contextFor(params),
          admin: isAdmin(),
          featureOn: on,
          ...(params.ws ? { projects: projectsOf(params.ws) ?? [] } : {}),
        },
        params,
      ),
      query(),
    );
  });
  const close = () => setOpen(false);
  const go = () => {
    const row = rows()[active()];
    if (!row) return;
    close();
    navigate(row.to);
  };

  return (
    <Dialog title="Search" primary="Go" onPrimary={go} onCancel={close}>
      <input
        type="text"
        role="combobox"
        aria-expanded="true"
        aria-controls="palette-list"
        aria-activedescendant={rows()[active()] ? `palette-${rows()[active()]!.id}` : undefined}
        aria-label="Search pages and actions"
        placeholder="Search pages and actions"
        autofocus
        autocomplete="off"
        value={query()}
        onInput={(e) => {
          setQuery(e.currentTarget.value);
          setActive(0);
        }}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault();
            setActive(moveActive(active(), e.key === "ArrowDown" ? 1 : -1, rows().length));
          }
        }}
      />
      <ul class="palette-list" id="palette-list" role="listbox" aria-label="Results">
        <For each={rows()} fallback={<li class="palette-none">Nothing matches.</li>}>
          {(row, at) => (
            <li
              id={`palette-${row.id}`}
              role="option"
              aria-selected={active() === at() ? "true" : "false"}
              class={{ "palette-row": true, "is-active": active() === at() }}
              onPointerMove={() => setActive(at())}
              onClick={() => {
                setActive(at());
                go();
              }}
            >
              <span class="palette-group">{row.group}</span>
              <span>{row.label}</span>
              <Show when={row.kind}>
                <span class="palette-kind">{row.kind}</span>
              </Show>
            </li>
          )}
        </For>
      </ul>
    </Dialog>
  );
}

function contextFor(params: { ws?: string; p?: string }) {
  return { ...(params.ws ? { ws: params.ws } : {}), ...(params.p ? { project: params.p } : {}) };
}
