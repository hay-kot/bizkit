import { useLocalStorage } from '@vueuse/core'
import { computed } from 'vue'

import type { Column } from '@/components/ui/DataTable.vue'
import { toCsv } from '@/lib/csv'
import type { EventItem } from '@/queries/analytics'

/** The columns a viewer can turn on and off. Event and time always show. */
export const OPTIONAL_COLUMNS = [
  { key: 'person', label: 'Person' },
  { key: 'url', label: 'URL' },
  { key: 'source', label: 'Source' },
  { key: 'referrer', label: 'Referrer' },
  { key: 'browser', label: 'Browser' },
  { key: 'os', label: 'OS' },
  { key: 'device', label: 'Device' },
  { key: 'country', label: 'Country' },
] as const

export type OptionalColumn = (typeof OPTIONAL_COLUMNS)[number]['key']

export const DEFAULT_COLUMNS: OptionalColumn[] = ['person', 'url', 'source']

/** Columns whose cells hold links or a hover title, so they sit above the row's hit area. */
const INTERACTIVE = new Set<string>(['person', 'url', 'time', 'menu'])

/** The table's columns for the optional ones turned on, in a fixed order. */
export function eventTableColumns(visible: readonly OptionalColumn[]): Column[] {
  const shown = OPTIONAL_COLUMNS.filter((c) => visible.includes(c.key))
  return [
    { key: 'event', label: 'Event', primary: true },
    ...shown.map((c) => ({ key: c.key, label: c.label })),
    { key: 'time', label: 'Time', class: 'text-right' },
    { key: 'menu', label: 'Actions', hidden: true, class: 'w-10' },
  ].map((c) => ({ ...c, interactive: INTERACTIVE.has(c.key) }))
}

/**
 * The viewer's column choice, kept in this browser. It is about the viewer,
 * not the project, so one choice covers every project.
 */
export function useEventColumns() {
  const stored = useLocalStorage<OptionalColumn[]>('bizkit.events.columns', [...DEFAULT_COLUMNS])
  const known = new Set<string>(OPTIONAL_COLUMNS.map((c) => c.key))
  const visible = computed({
    get: () => stored.value.filter((key) => known.has(key)),
    set: (next: OptionalColumn[]) => (stored.value = next),
  })
  const columns = computed(() => eventTableColumns(visible.value))
  return { visible, columns }
}

/**
 * The page the event came from. The scheme isn't stored, so it assumes
 * https: the snippet runs on served pages, which are https nearly always.
 */
export function eventUrl(event: EventItem): string | null {
  return event.host && event.path ? `https://${event.host}${event.path}` : null
}

/**
 * The explorer's `key=value` filter, or null when it can't be one: the key
 * is empty or holds `=`, which the server splits on, or the value is empty.
 */
export function propertyFilter(key: string, value: string): string | null {
  const name = key.trim()
  if (name === '' || name.includes('=') || value === '') return null
  return `${name}=${value}`
}

/** Who sent the event, as the table shows them. */
export function personLabel(event: EventItem): string {
  return event.display ?? event.user_id ?? 'Anonymous'
}

const CSV_HEADER = [
  'id',
  'time',
  'event',
  'person_id',
  'user_id',
  'person',
  'url',
  'host',
  'path',
  'referrer_host',
  'source',
  'browser',
  'os',
  'device',
  'country',
  'props',
]

/** Every field of the events as CSV, whatever columns are showing. */
export function eventsCsv(events: EventItem[]): string {
  return toCsv(
    CSV_HEADER,
    events.map((e) => [
      String(e.id),
      e.ts,
      e.name,
      e.person_id ?? '',
      e.user_id ?? '',
      e.display ?? '',
      eventUrl(e) ?? '',
      e.host ?? '',
      e.path ?? '',
      e.referrer_host ?? '',
      e.source,
      e.browser ?? '',
      e.os ?? '',
      e.device ?? '',
      e.country ?? '',
      JSON.stringify(e.props),
    ]),
  )
}
