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
  Cohort,
  InsightDisplay,
  InsightQuery,
  InsightResult,
  Interval,
  Measure,
  StepResult,
} from '@/queries/analytics'

/** The headline number, formatted. */
export interface InsightHeadline {
  label: string
  value: string
}

/** What an insight result shows: a number, then a chart, a ranked list, a funnel or cohorts. */
export interface InsightView {
  /** None for funnels and retention: the chart and the All cohorts row carry the totals. */
  headline?: InsightHeadline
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
  funnel?: StepResult[]
  cohorts?: Cohort[]
  /** Set when the range starts before raw retention. */
  missingBefore?: string
  /**
   * Whether `missingBefore` can point at People insights: only events
   * views count what traits could keep.
   */
  lifetimeHint?: boolean
  /** For lifecycle and retention: "new" or "first seen" means no activity since this day. */
  historySince?: string
  /** Buckets before raw history were left out. */
  historyCut?: boolean
  /**
   * The number a trend compares with the previous period; none for a
   * count, which ignores the range.
   */
  trendValue?: number
  /**
   * `trendValue` over the period just before, from a query run with
   * `compare`; none when it wasn't asked for or the period starts before
   * raw retention.
   */
  previousValue?: number
  /** Shares change in percentage points, everything else relative. */
  trendMode: 'relative' | 'points'
}

/**
 * How a result draws. `list` is the ranked `BarList`, which the API stores
 * as `bar`; `time` is a breakdown's values over time, stored as `line`.
 */
export type Display = 'line' | 'bar' | 'number' | 'list' | 'time' | 'funnel' | 'table'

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
    case 'lifecycle':
      return ['time', 'number']
    case 'count':
      return ['number']
    case 'funnel':
      return ['funnel']
    case 'retention':
      return ['table']
  }
}

function wantedDisplay(saved: InsightDisplay, view: InsightResult['view']): Display | undefined {
  if (saved === 'auto') return undefined
  if (view === 'series') return saved
  if (saved === 'bar') return 'list'
  if (saved === 'line' && (view === 'breakdown' || view === 'lifecycle')) return 'time'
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
  // Each draws one way only, so there is no choice to keep.
  if (display === 'funnel' || display === 'table') return 'auto'
  return display
}

const MEASURE_LABELS: Record<Measure, string> = {
  total: 'Events',
  users: 'Users',
  share: 'Share of active users',
  per_user: 'Users',
  lifecycle: 'Active users',
}

const NOT_SET = '(not set)'

function percent(ratio: number): number {
  return Math.round(ratio * 1000) / 10
}

function headline(label: string, value: number, share: boolean): InsightHeadline {
  return { label, value: share ? formatPercent(value) : formatNumber(value) }
}

/** How a chart's labels read, from all its points at once. */
interface LabelStyle {
  interval: Interval
  /** Hours name their day when the points span more than one. */
  days: number
  /** Days and weeks name their year when the points span more than one. */
  years: boolean
}

function labelStyle(interval: Interval, starts: string[]): LabelStyle {
  const first = starts[0] ?? ''
  const last = starts.at(-1) ?? ''
  return {
    interval,
    days: interval === 'hour' ? Math.ceil(starts.length / 24) : 0,
    years: first.slice(0, 4) !== last.slice(0, 4),
  }
}

/** A point's label. A week is named by its Monday. */
function pointLabel(start: string, style: LabelStyle): string {
  switch (style.interval) {
    case 'hour': {
      const time = `${start.slice(11, 16)} UTC`
      return style.days > 1 ? `${formatShortUtcDay(start)} ${time}` : time
    }
    case 'month':
      return formatUtcMonth(start)
    case 'day':
    case 'week':
      return style.years ? formatUtcDay(start) : formatShortUtcDay(start)
  }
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
type LifecycleResult = Extract<InsightResult, { view: 'lifecycle' }>

const LIFECYCLE_SERIES: ChartSeries[] = [
  { key: 'new', name: 'New', tone: 'primary' },
  { key: 'returning', name: 'Returning', tone: 'primary' },
  { key: 'resurrected', name: 'Resurrected', tone: 'primary' },
  { key: 'dormant', name: 'Dormant', tone: 'negative' },
]

/** Lifecycle states as stacked bars, dormant below zero. The open bucket has no dormant yet. */
function lifecycleChart(result: LifecycleResult, now: number): InsightView['chart'] {
  const starts = result.points.map((point) => point.start)
  const { kept, partialFrom } = startedBuckets(starts, result.interval, now)
  const style = labelStyle(result.interval, starts)
  return {
    series: LIFECYCLE_SERIES,
    points: result.points.slice(0, kept).map((point) => ({
      t: point.start,
      label: pointLabel(point.start, style),
      values: [point.new, point.returning, point.resurrected, point.dormant ? -point.dormant : 0],
    })),
    partialFrom,
    stacked: true,
  }
}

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
  const style = labelStyle(
    interval,
    first.points.map((point) => point.start),
  )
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
      label: pointLabel(point.start, style),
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
      const style = labelStyle(
        result.interval,
        result.points.map((point) => point.start),
      )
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
            label: pointLabel(point.start, style),
            values: [share ? percent(point.value) : point.value],
          })),
          partialFrom: started.partialFrom,
        },
        missingBefore: result.raw_since ? formatUtcDay(result.raw_since) : undefined,
        lifetimeHint: true,
        trendValue: result.value,
        previousValue: result.previous?.value ?? undefined,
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
        lifetimeHint: true,
        trendValue: result.value,
        previousValue: result.previous?.value ?? undefined,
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
        lifetimeHint: true,
        trendValue: result.users,
        previousValue: result.previous?.value ?? undefined,
        trendMode: 'relative',
      }
    case 'lifecycle':
      return {
        headline: headline('Active users', result.value, false),
        caption: `${formatNumber(result.points.reduce((sum, point) => sum + point.new, 0))} new`,
        chart: lifecycleChart(result, now),
        historySince: formatUtcDay(result.history_since),
        historyCut: result.raw_since != null,
        trendValue: result.value,
        previousValue: result.previous?.value ?? undefined,
        trendMode: 'relative',
      }
    case 'count':
      return {
        headline: headline('People', result.people, false),
        caption: `of ${formatNumber(result.known)} known`,
        trendMode: 'relative',
      }
    case 'funnel': {
      const entered = result.steps[0]?.people ?? 0
      return {
        caption: entered ? `${formatNumber(entered)} entered` : undefined,
        funnel: result.steps,
        missingBefore: result.raw_since ? formatUtcDay(result.raw_since) : undefined,
        trendMode: 'relative',
      }
    }
    case 'retention': {
      const n = result.cohorts.length
      return {
        caption: `${formatNumber(n)} ${n === 1 ? 'cohort' : 'cohorts'}`,
        cohorts: result.cohorts,
        missingBefore: result.raw_since ? formatUtcDay(result.raw_since) : undefined,
        historySince: formatUtcDay(result.history_since),
        trendMode: 'relative',
      }
    }
  }
}
