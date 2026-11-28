import { describe, expect, it } from 'vitest'

import type { SequenceReport } from '@/queries/mailing'

import {
  conversionTiles,
  engagementTiles,
  EVENTS_UNAVAILABLE,
  healthTiles,
  kpiTiles,
  messageRows,
  NO_GOAL,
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
  converted: 3,
}

const report: SequenceReport = {
  totals,
  previous: { ...totals, started: 8, sent: 20, bounced: 0, converted: 1 },
  series: [
    { day: '2026-11-27', started: 6, sent: 30, failed: 2, opened: 7, clicked: 3, converted: 1 },
    { day: '2026-11-28', started: 4, sent: 10, failed: 0, opened: 3, clicked: 1, converted: 2 },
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
      converted: 1,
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
      converted: 2,
      waiting: 4,
    },
  ],
  active: 4,
  events_reported: true,
}

const noon = Date.parse('2026-11-28T12:00:00Z')

describe('sequence overview', () => {
  it('builds KPI tiles with sparklines and an open last day', () => {
    const tiles = kpiTiles(report, true, noon, true)
    expect(tiles.map((tile) => [tile.label, tile.value, tile.previous])).toEqual([
      ['Started', 10, 8],
      ['Sent', 40, 20],
      ['Opened', 10, 10],
      ['Clicked', 4, 4],
      ['Converted', 3, 1],
    ])
    expect(tiles[1]!.series).toEqual([30, 10])
    expect(tiles[2]!.series).toEqual([7, 3])
    expect(tiles[4]!.series).toEqual([1, 2])
    expect(tiles[1]!.partialFrom).toBe(1)
    expect(tiles[2]!.unavailable).toBeUndefined()
    expect(tiles[4]!.unavailable).toBeUndefined()
    expect(kpiTiles(report, false, noon, true)[0]!.previous).toBeUndefined()
    expect(kpiTiles(report, false, noon, false)[4]!.unavailable).toBe(NO_GOAL)
  })

  it('leaves out days that have not begun', () => {
    const early = Date.parse('2026-11-27T08:00:00Z')
    expect(kpiTiles(report, false, early, true)[0]!.series).toEqual([6])
  })

  it('gives rates of sent mail, and says when events cannot arrive', () => {
    const tiles = healthTiles(report, true, noon)
    expect(tiles.map((tile) => [tile.label, tile.value, tile.previous])).toEqual([
      ['Failed', 2, 2],
      ['Skipped', 1, 1],
      ['Hard bounce rate', 0.05, 0],
      ['Spam complaint rate', 0.025, 0.05],
    ])
    expect(tiles[0]!.lowerIsBetter).toBe(true)
    expect(tiles[0]!.series).toEqual([2, 0])
    expect(tiles.every((tile) => tile.unavailable === undefined)).toBe(true)

    const smtp = healthTiles({ ...report, events_reported: false }, false, noon)
    expect(smtp.map((tile) => tile.unavailable)).toEqual([
      undefined,
      undefined,
      EVENTS_UNAVAILABLE,
      EVENTS_UNAVAILABLE,
    ])
    const none = healthTiles({ ...report, totals: { ...totals, sent: 0, bounced: 0 } }, false, noon)
    expect(none[2]!.value).toBe(0)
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
    expect(kpiTiles(untracked, false, noon, true)[2]!.unavailable).toBe(NOT_TRACKED)
    expect(messageRows(untracked, 'opened', true)).toEqual([])
    expect(messageRows(untracked, 'sent', true)).toHaveLength(2)
    expect(messageRows(untracked, 'converted', true)).toHaveLength(2)
    const newlyTracked = { ...report, previous: { ...totals, tracked: 0, opened: 0, clicked: 0 } }
    expect(engagementTiles(newlyTracked, true)[0]!.previous).toBeUndefined()
  })

  it('ranks messages by the chosen metric', () => {
    expect(
      messageRows(report, 'sent', true).map((row) => [row.label, row.value, row.secondary]),
    ).toEqual([
      ['1. Welcome', 9, undefined],
      ['2. Day one', 6, undefined],
    ])
    expect(
      messageRows(report, 'clicked', true).map((row) => [row.label, row.value, row.secondary]),
    ).toEqual([
      ['2. Day one', 3, 6],
      ['1. Welcome', 1, 9],
    ])
    expect(
      messageRows(report, 'converted', true).map((row) => [row.label, row.value, row.secondary]),
    ).toEqual([
      ['2. Day one', 2, 6],
      ['1. Welcome', 1, 9],
    ])
    expect(messageRows(report, 'converted', false)).toEqual([])
  })

  it('rates conversions over runs started, or asks for a goal', () => {
    const [tile] = conversionTiles(report, true, true)
    expect([tile!.value, tile!.previous, tile!.format]).toEqual([0.3, 0.125, 'percent'])
    const none = { ...report, totals: { ...totals, started: 0, converted: 0 } }
    expect(conversionTiles(none, false, true)[0]!.value).toBe(0)
    expect(conversionTiles(report, false, false)[0]!.unavailable).toBe(NO_GOAL)
  })
})
