/** The one place dates and times turn into text, so the app stays consistent. */

const dateFormat = new Intl.DateTimeFormat(undefined, {
  month: 'short',
  day: 'numeric',
  year: 'numeric',
})
const shortFormat = new Intl.DateTimeFormat(undefined, { month: 'short', day: 'numeric' })
const dateTimeFormat = new Intl.DateTimeFormat(undefined, {
  dateStyle: 'medium',
  timeStyle: 'medium',
})
const timeFormat = new Intl.DateTimeFormat(undefined, { timeStyle: 'short' })
const relativeFormat = new Intl.RelativeTimeFormat(undefined, { numeric: 'auto' })
const UNITS: [Intl.RelativeTimeFormatUnit, number][] = [
  ['second', 60],
  ['minute', 60],
  ['hour', 24],
  ['day', 7],
]

/** `Nov 22, 2026`, or `fallback` when there is no value. */
export function formatDate(value: string | null | undefined, fallback = '—'): string {
  return value ? dateFormat.format(new Date(value)) : fallback
}

/** `Nov 22`, for dates close to now. */
export function formatShortDate(value: string | null | undefined, fallback = '—'): string {
  return value ? shortFormat.format(new Date(value)) : fallback
}

const utcDayFormat = new Intl.DateTimeFormat(undefined, {
  month: 'short',
  day: 'numeric',
  year: 'numeric',
  timeZone: 'UTC',
})
const utcShortDayFormat = new Intl.DateTimeFormat(undefined, {
  month: 'short',
  day: 'numeric',
  timeZone: 'UTC',
})

/**
 * A UTC calendar day (`2026-11-22`, or a timestamp read in UTC) as
 * `Nov 22, 2026`. Analytics counts by UTC day, so its labels must not
 * shift into the viewer's time zone.
 */
export function formatUtcDay(value: string): string {
  return utcDayFormat.format(new Date(`${value.slice(0, 10)}T00:00:00Z`))
}

const utcMonthFormat = new Intl.DateTimeFormat(undefined, {
  month: 'short',
  year: 'numeric',
  timeZone: 'UTC',
})

/** The UTC calendar month of a day or timestamp, as `Nov 2026`. */
export function formatUtcMonth(value: string): string {
  return utcMonthFormat.format(new Date(`${value.slice(0, 10)}T00:00:00Z`))
}

/** A UTC calendar day as `Nov 22`. */
export function formatShortUtcDay(value: string): string {
  return utcShortDayFormat.format(new Date(`${value.slice(0, 10)}T00:00:00Z`))
}

/**
 * Two UTC days, both included, as `Nov 3 to Nov 24, 2026`. The year shows
 * once when both days share it, on each side when they don't, and one day
 * reads like `formatUtcDay`.
 */
export function formatDayRange(from: string, to: string): string {
  if (from === to) return formatUtcDay(from)
  const sameYear = from.slice(0, 4) === to.slice(0, 4)
  return `${sameYear ? formatShortUtcDay(from) : formatUtcDay(from)} to ${formatUtcDay(to)}`
}

/** True when `value` is before now. */
export function isPast(value: string): boolean {
  return new Date(value).getTime() < Date.now()
}

/** `Nov 22, 2026, 8:04:12 PM`, for a hover title next to a relative time. */
export function formatDateTime(value: string | null | undefined, fallback = '—'): string {
  return value ? dateTimeFormat.format(new Date(value)) : fallback
}

const dayTimeFormat = new Intl.DateTimeFormat(undefined, {
  month: 'short',
  day: 'numeric',
  hour: 'numeric',
  minute: '2-digit',
})

/**
 * `8:04 PM` when `value` is on the same local day as `start`, else
 * `Nov 25, 8:04 PM`, for a list of times that follow `start`.
 */
export function formatTimeAfter(value: string, start: string): string {
  const at = new Date(value)
  return at.toDateString() === new Date(start).toDateString()
    ? timeFormat.format(at)
    : dayTimeFormat.format(at)
}

/**
 * `2 minutes ago`, `yesterday`, up to a week back; older times fall back
 * to `formatDate`. `now` is for tests.
 */
export function formatRelative(
  value: string | null | undefined,
  fallback = '—',
  now = Date.now(),
): string {
  if (!value) return fallback
  let amount = (new Date(value).getTime() - now) / 1000
  for (const [unit, size] of UNITS) {
    if (Math.abs(amount) < size) return relativeFormat.format(Math.trunc(amount), unit)
    amount /= size
  }
  return formatDate(value)
}

const numberFormat = new Intl.NumberFormat(undefined)
const compactFormat = new Intl.NumberFormat(undefined, {
  notation: 'compact',
  maximumFractionDigits: 1,
})
const percentFormat = new Intl.NumberFormat(undefined, {
  style: 'percent',
  maximumFractionDigits: 1,
})

/** `1,284`. */
export function formatNumber(value: number): string {
  return numberFormat.format(value)
}

/** `1.3K`, for chart axes where space is short. */
export function formatCompactNumber(value: number): string {
  return compactFormat.format(value)
}

/** A ratio as a percent: `0.037` gives `3.7%`. */
export function formatPercent(ratio: number): string {
  return percentFormat.format(ratio)
}
