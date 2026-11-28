import type { BarListItem } from '@/components/ui/BarList.vue'
import type { StatTile } from '@/components/ui/StatTiles.vue'
import { openFrom } from '@/lib/chart'
import type { SequenceReport, SequenceTotals } from '@/queries/mailing'

const DAY_MS = 86_400_000

/** Why bounce and complaint rates can't be known for the workspace. */
export const EVENTS_UNAVAILABLE =
  "Bounces and complaints come from Mailgun's event webhook, and no signing key is set for this workspace's mail."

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
 * The KPI row: runs started, step mails sent and failed, each with a
 * sparkline. Previous values come only with `compare`.
 */
export function kpiTiles(
  report: SequenceReport | undefined,
  compare: boolean,
  now: number,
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
      label: 'Failed',
      value: totals?.failed ?? 0,
      previous: previous?.failed,
      series: points.map((point) => point.failed),
      partialFrom,
      lowerIsBetter: true,
    },
  ]
}

/** The health row: skips and the provider's bounce and complaint rates. */
export function healthTiles(report: SequenceReport | undefined, compare: boolean): StatTile[] {
  const totals = report?.totals
  const previous = compare ? (report?.previous ?? undefined) : undefined
  const unavailable = report && !report.events_reported ? EVENTS_UNAVAILABLE : undefined
  const rateOf = (t: SequenceTotals | undefined, key: 'bounced' | 'complained') =>
    t && rate(t[key], t.sent)
  return [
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
