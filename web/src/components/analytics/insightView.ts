import type { BarListItem } from '@/components/ui/BarList.vue'
import type { ChartPoint, ChartSeries } from '@/components/ui/TimeSeriesChart.vue'
import { bucketEnd } from '@/lib/chart'
import {
  formatNumber,
  formatPercent,
  formatShortUtcDay,
  formatUtcDay,
  formatUtcMonth,
} from '@/lib/format'
import type {
  InsightDisplay,
  InsightQuery,
  InsightResult,
  Interval,
  Measure,
} from '@/queries/analytics'

/** The headline number, formatted. */
export interface InsightHeadline {
  label: string
  value: string
}

/** What an insight result shows: a number, then a chart or a ranked list. */
export interface InsightView {
  headline: InsightHeadline
  /** A sentence under the number, such as "of 1,204 known". */
  caption?: string
  chart?: {
    points: ChartPoint[]
    series: ChartSeries[]
    partialFrom?: number
    /** Stacked bars: a breakdown's `total`, whose values add up per bucket. */
    stacked?: boolean
  }
  bars?: { items: BarListItem[]; valueLabel: string }
  /** Set when the range starts before raw retention. */
  missingBefore?: string
  /**
   * The number a trend compares with the previous period; none for a
   * count, which ignores the range.
   */
  trendValue?: number
  /** Shares change in percentage points, everything else relative. */
  trendMode: 'relative' | 'points'
}

/**
 * How a result draws. `list` is the ranked `BarList`, which the API stores
 * as `bar`; `time` is a breakdown's values over time, stored as `line`.
 */
export type Display = 'line' | 'bar' | 'number' | 'list' | 'time'

/** The displays a result can draw, its default first. */
export function displayOptions(result: InsightResult): Display[] {
  switch (result.view) {
    case 'series':
      return ['line', 'bar', 'number']
    case 'breakdown':
      // People breakdowns have no time.
      return result.interval ? ['list', 'time', 'number'] : ['list', 'number']
    case 'distribution':
      return ['list', 'number']
    case 'count':
      return ['number']
  }
}

function wantedDisplay(saved: InsightDisplay, view: InsightResult['view']): Display | undefined {
  if (saved === 'auto') return undefined
  if (view === 'series') return saved
  if (saved === 'bar') return 'list'
  if (saved === 'line' && view === 'breakdown') return 'time'
  return saved
}

/** The display a result draws with: the saved one when the result can draw it, else its default. */
export function resolveDisplay(saved: InsightDisplay, result: InsightResult): Display {
  const options = displayOptions(result)
  const wanted = wantedDisplay(saved, result.view)
  return wanted && options.includes(wanted) ? wanted : (options[0] ?? 'number')
}

/** Whether a breakdown over time reads people's current traits for past events. */
export function usesCurrentTraits(query: InsightQuery | undefined): boolean {
  return query?.kind === 'events' && query.breakdown?.source === 'trait'
}

/** What saving a picked display stores. */
export function storedDisplay(display: Display): InsightDisplay {
  if (display === 'list') return 'bar'
  if (display === 'time') return 'line'
  return display
}

const MEASURE_LABELS: Record<Measure, string> = {
  total: 'Events',
  users: 'Users',
  share: 'Share of active users',
  per_user: 'Users',
}

const NOT_SET = '(not set)'

function percent(ratio: number): number {
  return Math.round(ratio * 1000) / 10
}

function headline(label: string, value: number, share: boolean): InsightHeadline {
  return { label, value: share ? formatPercent(value) : formatNumber(value) }
}

/**
 * A point's label. Hours name the day too when the range has more than
 * one; a week is named by its Monday.
 */
function pointLabel(start: string, interval: Interval, days: number): string {
  switch (interval) {
    case 'hour': {
      const time = `${start.slice(11, 16)} UTC`
      return days > 1 ? `${formatShortUtcDay(start)} ${time}` : time
    }
    case 'month':
      return formatUtcMonth(start)
    case 'day':
    case 'week':
      return formatShortUtcDay(start)
  }
}

/** The days hourly points span: one label style for a whole chart. */
function hourDays(interval: Interval, points: number): number {
  return interval === 'hour' ? Math.ceil(points / 24) : 0
}

/**
 * The buckets to draw: those that have started, since buckets still
 * ahead would plot as zeros. The last one is open when it hasn't
 * ended.
 */
function startedBuckets(
  starts: string[],
  interval: Interval,
  now: number,
): { kept: number; partialFrom?: number } {
  const kept = starts.filter((start) => Date.parse(start) < now).length
  const last = starts[kept - 1]
  const open = last !== undefined && bucketEnd(last, interval) > now
  return { kept, partialFrom: open ? kept - 1 : undefined }
}

type BreakdownResult = Extract<InsightResult, { view: 'breakdown' }>

/** A breakdown's values over time: a series per row, then Other. */
function breakdownChart(result: BreakdownResult, now: number): InsightView['chart'] {
  const interval = result.interval
  if (!interval) return undefined
  const share = result.measure === 'share'
  const stacked = result.measure === 'total'
  const first = result.rows[0] ?? result.other
  // Nothing matched: the chart says so rather than drawing nothing.
  if (!first?.points) return { series: [], points: [], stacked }
  const rows = [...result.rows, ...(result.other ? [result.other] : [])]
  const { kept, partialFrom } = startedBuckets(
    first.points.map((point) => point.start),
    interval,
    now,
  )
  const days = hourDays(interval, first.points.length)
  return {
    series: rows.map((row): ChartSeries => {
      const other = row === result.other
      return {
        // By value, not rank, so a hidden value stays hidden when a refetch reorders them.
        key: other
          ? 'other'
          : row.value === null || row.value === undefined
            ? 'unset'
            : `v:${row.value}`,
        name: other ? 'Other' : (row.value ?? NOT_SET),
        tone: other ? 'other' : row.value === null || row.value === undefined ? 'unset' : 'primary',
        unit: share ? '%' : undefined,
      }
    }),
    points: first.points.slice(0, kept).map((point, n) => ({
      t: point.start,
      label: pointLabel(point.start, interval, days),
      values: rows.map((row) => {
        const value = row.points?.[n]?.value ?? 0
        return share ? percent(value) : value
      }),
    })),
    partialFrom,
    stacked,
  }
}

/**
 * Maps a result to what the page draws, by its `view`. `now` (ms) cuts
 * off buckets still ahead and marks the one still open.
 */
export function insightView(result: InsightResult, now: number): InsightView {
  switch (result.view) {
    case 'series': {
      const share = result.measure === 'share'
      const days = hourDays(result.interval, result.points.length)
      const started = startedBuckets(
        result.points.map((point) => point.start),
        result.interval,
        now,
      )
      const kept = result.points.slice(0, started.kept)
      return {
        headline: headline(MEASURE_LABELS[result.measure], result.value, share),
        caption: share ? `of ${formatNumber(result.active ?? 0)} active users` : undefined,
        chart: {
          series: [
            share
              ? { name: 'Share', tone: 'primary', unit: '%' }
              : { name: MEASURE_LABELS[result.measure], tone: 'primary' },
          ],
          points: kept.map((point) => ({
            t: point.start,
            label: pointLabel(point.start, result.interval, days),
            values: [share ? percent(point.value) : point.value],
          })),
          partialFrom: started.partialFrom,
        },
        missingBefore: result.raw_since ? formatUtcDay(result.raw_since) : undefined,
        trendValue: result.value,
        trendMode: share ? 'points' : 'relative',
      }
    }
    case 'breakdown': {
      const share = result.measure === 'share'
      const people = result.measure === undefined || result.measure === null
      const label = people ? 'People' : MEASURE_LABELS[result.measure ?? 'total']
      const rows = [...result.rows, ...(result.other ? [result.other] : [])]
      return {
        headline: headline(label, result.value, share),
        caption: people
          ? `of ${formatNumber(result.active ?? 0)} known`
          : share
            ? `of ${formatNumber(result.active ?? 0)} active users`
            : undefined,
        chart: breakdownChart(result, now),
        bars: {
          valueLabel: share ? 'Share (%)' : label,
          items: rows.map((row, at) => {
            const other = row === result.other
            return {
              key: other ? 'other' : `${at}:${row.value ?? ''}`,
              label: other ? 'Other' : (row.value ?? NOT_SET),
              value: share ? percent(row.result) : row.result,
            }
          }),
        },
        missingBefore: result.raw_since ? formatUtcDay(result.raw_since) : undefined,
        trendValue: result.value,
        trendMode: share ? 'points' : 'relative',
      }
    }
    case 'distribution':
      return {
        headline: headline('Users', result.users, false),
        caption: 'people with a stored ID who did it at least once',
        bars: {
          valueLabel: 'Users',
          items: result.buckets.map((bucket) => ({
            key: String(bucket.times),
            label: `${bucket.times}${bucket.or_more ? '+' : ''} ${bucket.times === 1 ? 'time' : 'times'}`,
            value: bucket.users,
          })),
        },
        missingBefore: result.raw_since ? formatUtcDay(result.raw_since) : undefined,
        trendValue: result.users,
        trendMode: 'relative',
      }
    case 'count':
      return {
        headline: headline('People', result.people, false),
        caption: `of ${formatNumber(result.known)} known`,
        trendMode: 'relative',
      }
  }
}
