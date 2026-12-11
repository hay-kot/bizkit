import type { JSX } from "@solidjs/web";
import { For, Match, Switch, createEffect } from "solid-js";
import { EmptyState } from "./EmptyState";
import { Skeleton } from "./Skeleton";

export type Column<R> = {
  key: string;
  label: string;
  /** A grid track such as `120px` or `minmax(0, 2fr)`. Default `minmax(0, 1fr)`. */
  width?: string;
  /** Right-align the cell: actions and numbers. */
  end?: boolean;
  /** Buttons rather than a value: a stacked row on a narrow screen shows them without the column's label. */
  actions?: boolean;
  cell: (row: R) => JSX.Element;
};

/**
 * Rows compared by column, as a CSS grid. `rows` is undefined while loading (skeleton rows keep the room),
 * an `error` replaces the rows, and no rows show `empty`. `onRow` makes a row a button.
 */
export function Table<R>(props: {
  label: string;
  columns: Column<R>[];
  rows: R[] | undefined;
  error?: string;
  empty?: JSX.Element;
  onRow?: (row: R) => void;
  /** Rows arrive while the page is open: a row added after the first ones fades in. */
  live?: boolean;
}) {
  // Rows from the first load show at once; only later ones fade in. The effect runs after the first rows
  // are in the page, so they never count as new.
  let primed = false;
  createEffect(
    () => props.rows !== undefined,
    (loaded) => {
      if (loaded) primed = true;
    },
  );
  const tracks = () => props.columns.map((column) => column.width ?? "minmax(0, 1fr)").join(" ");
  return (
    <Switch
      fallback={
        <div class="table-scroll">
          <div class="table" role="table" aria-label={props.label}>
            <div class="tr th" role="row" style={{ "grid-template-columns": tracks() }}>
              <For each={props.columns}>
                {(column) => (
                  <span class={{ td: true, "td-end": !!column.end }} role="columnheader">
                    {column.label}
                  </span>
                )}
              </For>
            </div>
            <For each={props.rows}>
              {(row) => {
                const fresh = !!props.live && primed;
                return (
                  <div
                    class={{ tr: true, "is-link": !!props.onRow, "is-new": fresh }}
                    role="row"
                    style={{ "grid-template-columns": tracks() }}
                    tabindex={props.onRow ? 0 : undefined}
                    onClick={() => props.onRow?.(row)}
                    onKeyDown={(e) => {
                      if (props.onRow && (e.key === "Enter" || e.key === " ")) {
                        e.preventDefault();
                        props.onRow(row);
                      }
                    }}
                  >
                    <For each={props.columns}>
                      {(column) => (
                        <span
                          class={{
                            td: true,
                            "td-end": !!column.end,
                            "td-actions": !!column.actions,
                          }}
                          role="cell"
                          data-label={column.label}
                        >
                          {column.cell(row)}
                        </span>
                      )}
                    </For>
                  </div>
                );
              }}
            </For>
          </div>
        </div>
      }
    >
      <Match when={props.error}>
        <p class="error" role="alert">
          {props.error}
        </p>
      </Match>
      <Match when={props.rows === undefined}>
        <Skeleton lines={4} />
      </Match>
      <Match when={props.rows?.length === 0}>
        {props.empty ?? <EmptyState title="Nothing here yet" />}
      </Match>
    </Switch>
  );
}
