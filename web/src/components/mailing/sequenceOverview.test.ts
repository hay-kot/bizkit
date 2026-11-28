import { describe, expect, it } from 'vitest'

import type { SequenceReport } from '@/queries/mailing'

import {
  engagementTiles,
  EVENTS_UNAVAILABLE,
  healthTiles,
  kpiTiles,
  messageRows,
  NOT_TRACKED,
  reachRows,
  waitingRows,
} from './sequenceOverview'

const totals = {
  started: 10,
  sent: 40,
  failed: 2,
  skipped: 1,
  bounced: 2,
  complained: 1,
  tracked: 20,
  opened: 10,
  clicked: 4,
}

const report: SequenceReport = {
  totals,
  previous: { ...totals, started: 8, sent: 20, bounced: 0 },
  series: [
    { day: '2026-11-27', started: 6, sent: 30, failed: 2, opened: 7, clicked: 3 },
    { day: '2026-11-28', started: 4, sent: 10, failed: 0, opened: 3, clicked: 1 },
  ],
  steps: [
    {
      step_id: 'a',
      position: 0,
      subject: 'Welcome',
      reached: 10,
      sent: 9,
      opened: 3,
      clicked: 1,
      waiting: 0,
    },
    {
      step_id: 'b',
      position: 1,
      subject: 'Day one',
      reached: 6,
      sent: 6,
      opened: 5,
      clicked: 3,
      waiting: 4,
    },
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
      ['Opened', 10, 10],
      ['Clicked', 4, 4],
      ['Failed', 2, 2],
    ])
    expect(tiles[1]!.series).toEqual([30, 10])
    expect(tiles[2]!.series).toEqual([7, 3])
    expect(tiles[1]!.partialFrom).toBe(1)
    expect(tiles[4]!.lowerIsBetter).toBe(true)
    expect(tiles[2]!.unavailable).toBeUndefined()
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

  it('rates opens and clicks over tracked mail, or says nothing was tracked', () => {
    const tiles = engagementTiles(report, false)
    expect(tiles.map((tile) => [tile.label, tile.value, tile.format])).toEqual([
      ['Open rate', 0.5, 'percent'],
      ['Click rate', 0.2, 'percent'],
    ])
    const untracked = { ...report, totals: { ...totals, tracked: 0, opened: 0, clicked: 0 } }
    expect(engagementTiles(untracked, false).map((tile) => tile.unavailable)).toEqual([
      NOT_TRACKED,
      NOT_TRACKED,
    ])
    expect(kpiTiles(untracked, false, noon)[2]!.unavailable).toBe(NOT_TRACKED)
    expect(messageRows(untracked, 'opened')).toEqual([])
    expect(messageRows(untracked, 'sent')).toHaveLength(2)
    const newlyTracked = { ...report, previous: { ...totals, tracked: 0, opened: 0, clicked: 0 } }
    expect(engagementTiles(newlyTracked, true)[0]!.previous).toBeUndefined()
  })

  it('ranks messages by the chosen metric', () => {
    expect(messageRows(report, 'sent').map((row) => [row.label, row.value, row.secondary])).toEqual(
      [
        ['1. Welcome', 9, undefined],
        ['2. Day one', 6, undefined],
      ],
    )
    expect(
      messageRows(report, 'clicked').map((row) => [row.label, row.value, row.secondary]),
    ).toEqual([
      ['2. Day one', 3, 6],
      ['1. Welcome', 1, 9],
    ])
  })
})
