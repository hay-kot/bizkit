import { describe, expect, it } from 'vitest'

import type { SequenceReport } from '@/queries/mailing'

import {
  EVENTS_UNAVAILABLE,
  healthTiles,
  kpiTiles,
  reachRows,
  waitingRows,
} from './sequenceOverview'

const totals = { started: 10, sent: 40, failed: 2, skipped: 1, bounced: 2, complained: 1 }

const report: SequenceReport = {
  totals,
  previous: { ...totals, started: 8, sent: 20, bounced: 0 },
  series: [
    { day: '2026-11-27', started: 6, sent: 30, failed: 2 },
    { day: '2026-11-28', started: 4, sent: 10, failed: 0 },
  ],
  steps: [
    {
      step_id: 'a',
      position: 0,
      subject: 'Welcome',
      reached: 10,
      sent: 9,
      waiting: 0,
    },
    { step_id: 'b', position: 1, subject: 'Day one', reached: 6, sent: 6, waiting: 4 },
  ],
  active: 4,
  events_reported: true,
}

const noon = Date.parse('2026-11-28T12:00:00Z')

describe('sequence overview', () => {
  it('builds KPI tiles with sparklines and an open last day', () => {
    const tiles = kpiTiles(report, true, noon)
    expect(tiles.map((tile) => [tile.label, tile.value, tile.previous])).toEqual([
      ['Started', 10, 8],
      ['Sent', 40, 20],
      ['Failed', 2, 2],
    ])
    expect(tiles[1]!.series).toEqual([30, 10])
    expect(tiles[1]!.partialFrom).toBe(1)
    expect(tiles[2]!.lowerIsBetter).toBe(true)
    expect(kpiTiles(report, false, noon)[0]!.previous).toBeUndefined()
  })

  it('leaves out days that have not begun', () => {
    const early = Date.parse('2026-11-27T08:00:00Z')
    expect(kpiTiles(report, false, early)[0]!.series).toEqual([6])
  })

  it('gives rates of sent mail, and says when events cannot arrive', () => {
    const tiles = healthTiles(report, true)
    expect(tiles.map((tile) => [tile.label, tile.value, tile.previous])).toEqual([
      ['Skipped', 1, 1],
      ['Hard bounce rate', 0.05, 0],
      ['Spam complaint rate', 0.025, 0.05],
    ])
    expect(tiles.every((tile) => tile.unavailable === undefined)).toBe(true)

    const smtp = healthTiles({ ...report, events_reported: false }, false)
    expect(smtp.map((tile) => tile.unavailable)).toEqual([
      undefined,
      EVENTS_UNAVAILABLE,
      EVENTS_UNAVAILABLE,
    ])
    const none = healthTiles({ ...report, totals: { ...totals, sent: 0, bounced: 0 } }, false)
    expect(none[1]!.value).toBe(0)
  })

  it('lists step reach and who waits where', () => {
    expect(reachRows(report)).toEqual([
      { key: 'a', label: '1. Welcome', value: 10, secondary: 9 },
      { key: 'b', label: '2. Day one', value: 6, secondary: 6 },
    ])
    expect(waitingRows(report)).toEqual([{ key: 'b', label: '2. Day one', value: 4 }])
    expect(waitingRows(undefined)).toEqual([])
  })
})
