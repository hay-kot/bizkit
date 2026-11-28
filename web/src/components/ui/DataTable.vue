<script setup lang="ts" generic="T">
import { ChevronRight } from 'lucide-vue-next'
import { computed, ref, useId, useSlots, watch, watchEffect, type Component } from 'vue'
import type { RouteLocationRaw } from 'vue-router'

import ErrorAlert from '@/components/ErrorAlert.vue'
import EmptyState from '@/components/EmptyState.vue'

import SkeletonRows from './SkeletonRows.vue'
import { stretchedTarget as target } from './stretchedTarget'

export interface Column {
  /** Names the cell slot: `#cell-<key>`. Without a slot the cell is empty. */
  key: string
  label: string
  /** Visually hidden header, for action columns. */
  hidden?: boolean
  /** Classes for the header and cells, such as a width or `text-right`. */
  class?: string
  /**
   * The cell that carries the row's link or button when rows are clickable.
   * Defaults to the first column that is neither hidden nor interactive.
   */
  primary?: boolean
  /**
   * The cell holds its own controls (buttons, menus, a copy button), so it
   * sits above the row's hit area and clicks in it never open the row.
   */
  interactive?: boolean
}

/**
 * The app's table: skeleton while loading, the error, an empty state, or the
 * rows. Fill cells with `#cell-<key>="{ row }"` slots.
 *
 * `rowTo` makes each row a link to a page (return `undefined` for a row that
 * goes nowhere) and `@row-click` makes each row open something on the page,
 * such as a panel. Either way the primary cell renders the one real link or
 * button, and its hit area stretches over the row.
 *
 * An `#expanded="{ row }"` slot makes rows expandable: a chevron in a leading
 * column opens a full-width row under the row with the slot's content. Rows
 * with no `rowTo` or `@row-click` then expand when clicked.
 */
const props = withDefaults(
  defineProps<{
    columns: Column[]
    rows: T[] | undefined
    rowKey: (row: T) => string
    rowTo?: (row: T) => RouteLocationRaw | undefined
    /**
     * A tooltip for the row's link or button. The hit area covers the row, so
     * a `title` on anything else in a clickable row never shows.
     */
    rowTitle?: (row: T) => string | undefined
    loading?: boolean
    error?: unknown
    empty?: { title: string; message?: string; icon?: Component }
    rowClass?: (row: T) => string
    label?: string
    /** Declared as a prop, not an emit, so the table knows whether rows are clickable. */
    onRowClick?: (row: T) => void
  }>(),
  {
    rowTo: undefined,
    rowTitle: undefined,
    loading: false,
    error: undefined,
    empty: undefined,
    rowClass: undefined,
    label: undefined,
    onRowClick: undefined,
  },
)

defineSlots<
  {
    [K in `cell-${string}`]?: (props: { row: T }) => unknown
  } & {
    /** Actions under the empty state, such as a create button. */
    'empty-action'?: () => unknown
    /** The content of an expanded row; its presence makes rows expandable. */
    expanded?: (props: { row: T }) => unknown
  }
>()

const slots = useSlots()
const expandable = computed(() => slots.expanded !== undefined)
const tableId = useId()
const open = ref(new Set<string>())

function isOpen(row: T): boolean {
  return open.value.has(props.rowKey(row))
}

function toggle(row: T) {
  const key = props.rowKey(row)
  const next = new Set(open.value)
  if (!next.delete(key)) next.add(key)
  open.value = next
}

// Rows that left (a new filter or range) close, so they don't come back
// open later. Rows that stay, as when Load more appends, keep their state.
watch(
  () => props.rows,
  (rows) => {
    if (!open.value.size) return
    const present = new Set((rows ?? []).map(props.rowKey))
    const kept = new Set([...open.value].filter((key) => present.has(key)))
    if (kept.size !== open.value.size) open.value = kept
  },
)

function detailId(row: T): string {
  return `${tableId}-${props.rowKey(row)}`
}

/** What a click on the row does: the caller's handler, else expanding it. */
const rowAction = computed(
  () => props.onRowClick ?? (expandable.value ? (row: T) => toggle(row) : undefined),
)

const primaryKey = computed(
  () =>
    (props.columns.find((c) => c.primary) ?? props.columns.find((c) => !c.hidden && !c.interactive))
      ?.key,
)

if (import.meta.env.DEV) {
  watchEffect(() => {
    if (!props.rowTo && !rowAction.value) return
    const at = props.columns.findIndex((c) => c.key === primaryKey.value)
    if (props.columns.slice(0, at + 1).some((c) => c.interactive)) {
      console.warn(
        `DataTable: the primary column "${primaryKey.value}" is interactive or comes after an interactive column, so the row's hit area covers that column's controls.`,
      )
    }
  })
}

const entries = computed(() => (props.rows ?? []).map((row) => ({ row, to: props.rowTo?.(row) })))

function clickable(to: RouteLocationRaw | undefined): boolean {
  return to !== undefined || rowAction.value !== undefined
}

function cellClass(column: Column) {
  // Only `relative`, no z-index: a z-index would make each cell a stacking
  // context, and a menu opened in one row would slide under the next row's
  // cell. Positioned cells after the primary one already paint above its
  // ::after, so keep the primary column before interactive ones.
  return [column.class, column.interactive ? 'relative' : '']
}
</script>

<template>
  <SkeletonRows v-if="loading" />
  <ErrorAlert v-else-if="error" :error="error" />
  <EmptyState
    v-else-if="!rows?.length && empty"
    :title="empty.title"
    :message="empty.message"
    :icon="empty.icon"
  >
    <slot name="empty-action" />
  </EmptyState>
  <div v-else class="overflow-x-auto rounded-box border border-base-300 bg-base-100">
    <table class="table" :aria-label="label">
      <thead>
        <tr>
          <th v-if="expandable" scope="col" class="w-10">
            <span class="sr-only">Details</span>
          </th>
          <th v-for="column in columns" :key="column.key" scope="col" :class="column.class">
            <span :class="column.hidden ? 'sr-only' : ''">{{ column.label }}</span>
          </th>
        </tr>
      </thead>
      <tbody>
        <template v-for="{ row, to } in entries" :key="rowKey(row)">
          <tr
            :class="[
              clickable(to) ? 'relative cursor-pointer transition-colors hover:bg-base-200' : '',
              rowClass?.(row),
            ]"
          >
            <!-- z-10 lifts the toggle over the primary cell's stretched hit
                 area, which paints above earlier cells. It holds no menu, so
                 its stacking context can't hide one under the next row. -->
            <td v-if="expandable" class="relative z-10 w-10">
              <button
                type="button"
                class="btn btn-square btn-ghost btn-xs"
                :aria-expanded="isOpen(row)"
                :aria-controls="isOpen(row) ? detailId(row) : undefined"
                :aria-label="isOpen(row) ? 'Hide details' : 'Show details'"
                @click="toggle(row)"
              >
                <ChevronRight
                  class="size-4 transition-transform"
                  :class="isOpen(row) ? 'rotate-90' : ''"
                  aria-hidden="true"
                />
              </button>
            </td>
            <td v-for="column in columns" :key="column.key" :class="cellClass(column)">
              <RouterLink
                v-if="column.key === primaryKey && to !== undefined"
                :to="to"
                :title="rowTitle?.(row)"
                :class="target"
              >
                <slot :name="`cell-${column.key}`" :row="row" />
              </RouterLink>
              <button
                v-else-if="column.key === primaryKey && rowAction"
                type="button"
                class="cursor-pointer text-start"
                :class="target"
                :title="rowTitle?.(row)"
                @click="rowAction(row)"
              >
                <slot :name="`cell-${column.key}`" :row="row" />
              </button>
              <slot v-else :name="`cell-${column.key}`" :row="row" />
            </td>
          </tr>
          <tr v-if="expandable && isOpen(row)" :id="detailId(row)" class="bg-base-200/50">
            <td :colspan="columns.length + 1">
              <slot name="expanded" :row="row" />
            </td>
          </tr>
        </template>
      </tbody>
    </table>
  </div>
</template>
