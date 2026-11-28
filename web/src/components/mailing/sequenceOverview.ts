import type { BarListItem } from '@/components/ui/BarList.vue'
import type { StatTile } from '@/components/ui/StatTiles.vue'
import { openFrom } from '@/lib/chart'
import type { SequenceReport, SequenceTotals } from '@/queries/mailing'

const DAY_MS = 86_400_000

/** Why bounce and complaint rates can't be known for the workspace. */
export const EVENTS_UNAVAILABLE =
  "Bounces and complaints come from Mailgun's event webhook, and no signing key is set for this workspace's mail."

/** Why opens and clicks can't be known for the range. */
export const NOT_TRACKED =
  'No mail sent in this range was tracked. Turn on tracking in the sequence settings.'

/** Why conversions can't be known: the sequence names no goal. */
export const NO_GOAL = 'Pick a conversion goal in the sequence settings.'

/** What the open rate counts, for the engagement row. */
export const OPENS_APPROXIMATE =
  'Of tracked mails sent in this range. Opens are approximate: mail apps and scanners that load images count, and apps that block images hide real opens.'

const startOf = (day: string) => `${day}T00:00:00Z`

/** The days that have begun at `now`, and the index of the one still running. */
function begun(report: SequenceReport, now: number) {
  const points = report.series.filter((point) => Date.parse(startOf(point.day)) < now)
  const partialFrom = openFrom(
    points.map((point) => startOf(point.day)),
    DAY_MS,
    now,
  )
  return { points, partialFrom }
}

function rate(part: number, whole: number): number {
  return whole === 0 ? 0 : part / whole
}

/**
 * The KPI row: runs started, step mails sent, opened, clicked and
 * converted, each with a sparkline. Previous values come only with
 * `compare`. Opens and clicks read "Not available" when no mail in the
 * range was tracked, and Converted when the sequence has no goal.
 */
export function kpiTiles(
  report: SequenceReport | undefined,
  compare: boolean,
  now: number,
  hasGoal: boolean,
): StatTile[] {
  const totals = report?.totals
  const previous = compare ? (report?.previous ?? undefined) : undefined
  const { points, partialFrom } = report
    ? begun(report, now)
    : { points: [], partialFrom: undefined }
  return [
    {
      label: 'Started',
      value: totals?.started ?? 0,
      previous: previous?.started,
      series: points.map((point) => point.started),
      partialFrom,
    },
    {
      label: 'Sent',
      value: totals?.sent ?? 0,
      previous: previous?.sent,
      series: points.map((point) => point.sent),
      partialFrom,
    },
    {
      label: 'Opened',
      value: totals?.opened ?? 0,
      previous: previous?.opened,
      series: points.map((point) => point.opened),
      partialFrom,
      unavailable: untracked(report),
    },
    {
      label: 'Clicked',
      value: totals?.clicked ?? 0,
      previous: previous?.clicked,
      series: points.map((point) => point.clicked),
      partialFrom,
      unavailable: untracked(report),
    },
    {
      label: 'Converted',
      value: totals?.converted ?? 0,
      previous: previous?.converted,
      series: points.map((point) => point.converted),
      partialFrom,
      unavailable: hasGoal ? undefined : NO_GOAL,
    },
  ]
}

function untracked(report: SequenceReport | undefined): string | undefined {
  return report && report.totals.tracked === 0 ? NOT_TRACKED : undefined
}

/** The engagement row: open and click rates of the tracked mails sent. */
export function engagementTiles(report: SequenceReport | undefined, compare: boolean): StatTile[] {
  const totals = report?.totals
  const previous = compare ? (report?.previous ?? undefined) : undefined
  const unavailable = untracked(report)
  // A period with no tracked mail has no rate, so there's nothing to compare.
  const rateOf = (t: SequenceTotals | undefined, key: 'opened' | 'clicked') =>
    t && t.tracked > 0 ? rate(t[key], t.tracked) : undefined
  return [
    {
      label: 'Open rate',
      value: rateOf(totals, 'opened') ?? 0,
      previous: rateOf(previous, 'opened'),
      format: 'percent',
      unavailable,
    },
    {
      label: 'Click rate',
      value: rateOf(totals, 'clicked') ?? 0,
      previous: rateOf(previous, 'clicked'),
      format: 'percent',
      unavailable,
    },
  ]
}

/**
 * The conversion row: of the runs started in the range, the share whose
 * contact reached the goal in its window.
 */
export function conversionTiles(
  report: SequenceReport | undefined,
  compare: boolean,
  hasGoal: boolean,
): StatTile[] {
  const previous = compare ? (report?.previous ?? undefined) : undefined
  const rateOf = (t: SequenceTotals | undefined) =>
    t && t.started > 0 ? rate(t.converted, t.started) : undefined
  return [
    {
      label: 'Conversion rate',
      value: rateOf(report?.totals) ?? 0,
      previous: rateOf(previous),
      format: 'percent',
      unavailable: hasGoal ? undefined : NO_GOAL,
    },
  ]
}

/** What the message leaderboard ranks steps by. */
export type MessageMetric = 'sent' | 'opened' | 'clicked' | 'converted'

/**
 * The message leaderboard: steps ranked by `metric` among the runs started
 * in the range, with the mails sent beside it. Converted credits each
 * conversion to the last step mail sent before it. Opens and clicks give
 * no rows when nothing in the range was tracked, and conversions none
 * without a goal, so the list shows its empty text rather than zeros.
 */
export function messageRows(
  report: SequenceReport | undefined,
  metric: MessageMetric,
  hasGoal: boolean,
): BarListItem[] {
  if ((metric === 'opened' || metric === 'clicked') && untracked(report)) return []
  if (metric === 'converted' && !hasGoal) return []
  return [...(report?.steps ?? [])]
    .sort((a, b) => b[metric] - a[metric] || a.position - b.position)
    .map((step) => ({
      key: step.step_id,
      label: stepLabel(step),
      value: step[metric],
      secondary: metric === 'sent' ? undefined : step.sent,
    }))
}

/**
 * The health row: failed and skipped steps and the provider's bounce and
 * complaint rates. Failed has a sparkline, so it needs `now`.
 */
export function healthTiles(
  report: SequenceReport | undefined,
  compare: boolean,
  now: number,
): StatTile[] {
  const { points, partialFrom } = report
    ? begun(report, now)
    : { points: [], partialFrom: undefined }
  const totals = report?.totals
  const previous = compare ? (report?.previous ?? undefined) : undefined
  const unavailable = report && !report.events_reported ? EVENTS_UNAVAILABLE : undefined
  const rateOf = (t: SequenceTotals | undefined, key: 'bounced' | 'complained') =>
    t && rate(t[key], t.sent)
  return [
    {
      label: 'Failed',
      value: totals?.failed ?? 0,
      previous: previous?.failed,
      series: points.map((point) => point.failed),
      partialFrom,
      lowerIsBetter: true,
    },
    {
      label: 'Skipped',
      value: totals?.skipped ?? 0,
      previous: previous?.skipped,
      lowerIsBetter: true,
    },
    {
      label: 'Hard bounce rate',
      value: rateOf(totals, 'bounced') ?? 0,
      previous: rateOf(previous, 'bounced'),
      format: 'percent',
      lowerIsBetter: true,
      unavailable,
    },
    {
      label: 'Spam complaint rate',
      value: rateOf(totals, 'complained') ?? 0,
      previous: rateOf(previous, 'complained'),
      format: 'percent',
      lowerIsBetter: true,
      unavailable,
    },
  ]
}

const stepLabel = (step: { position: number; subject: string }) =>
  `${step.position + 1}. ${step.subject}`

/** Step reach: each step's runs reached, as a share of the runs started. */
export function reachRows(report: SequenceReport | undefined): BarListItem[] {
  return (report?.steps ?? []).map((step) => ({
    key: step.step_id,
    label: stepLabel(step),
    value: step.reached,
    secondary: step.sent,
  }))
}

/** The runs in the sequence now, by the step they wait for. */
export function waitingRows(report: SequenceReport | undefined): BarListItem[] {
  return (report?.steps ?? [])
    .filter((step) => step.waiting > 0)
    .map((step) => ({ key: step.step_id, label: stepLabel(step), value: step.waiting }))
}
