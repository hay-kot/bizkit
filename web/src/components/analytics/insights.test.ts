import { describe, expect, it } from 'vitest'

import {
  breakdownOfChoice,
  describeQuery,
  draftFromLink,
  draftOf,
  emptyInsight,
  funnelProblem,
  isRunnable,
  linkFromExplorer,
  opsForChoice,
  queryOf,
} from './insightDraft'
import { formatUtcDay } from '@/lib/format'
import type { InsightResult } from '@/queries/analytics'

import {
  displayOptions,
  insightView,
  resolveDisplay,
  storedDisplay,
  usesCurrentTraits,
} from './insightView'

describe('funnel and retention drafts', () => {
  const funnel = {
    ...emptyInsight(),
    kind: 'funnel' as const,
    funnel: {
      windowDays: 14,
      steps: [
        { kind: 'page' as const, match: ' /pricing ' },
        { kind: 'event' as const, match: 'signup' },
      ],
    },
  }

  it('send a funnel its trimmed steps and window, and nothing else', () => {
    expect(
      queryOf({ ...funnel, event: 'x', filters: [{ key: 'a', op: 'is_set', value: '' }] }),
    ).toEqual({
      kind: 'funnel',
      steps: [
        { kind: 'page', match: '/pricing' },
        { kind: 'event', match: 'signup' },
      ],
      window_days: 14,
    })
  })

  it('send retention its return event only when one is picked', () => {
    const retention = { ...emptyInsight(), kind: 'retention' as const }
    expect(queryOf(retention)).toEqual({ kind: 'retention' })
    expect(queryOf({ ...retention, event: ' signup ' })).toEqual({
      kind: 'retention',
      event: 'signup',
    })
  })

  it('run a funnel only with valid steps and window', () => {
    expect(isRunnable(funnel)).toBe(true)
    const step = (match: string, kind: 'page' | 'event' = 'page') => ({
      ...funnel,
      funnel: { ...funnel.funnel, steps: [{ kind, match }, funnel.funnel.steps[1]!] },
    })
    expect(funnelProblem(step('pricing').funnel)).toBe('Step 1 needs a path starting with /.')
    expect(isRunnable(step('/docs/*'))).toBe(true)
    expect(funnelProblem(step('has space', 'event').funnel)).toBe('Step 1 needs an event name.')
    expect(funnelProblem(step('', 'event').funnel)).toBe('Step 1 needs an event name.')
    expect(funnelProblem({ ...funnel.funnel, steps: funnel.funnel.steps.slice(0, 1) })).toBe(
      'A funnel needs 2 to 8 steps.',
    )
    expect(funnelProblem({ ...funnel.funnel, windowDays: 0 })).toBe(
      'The window must be 1 to 90 days.',
    )
    expect(funnelProblem({ ...funnel.funnel, windowDays: 1.5 })).toBeDefined()
    // The cap counts the stored, percent-encoded bytes: 200 ü are 1,200.
    expect(funnelProblem(step(`/${'ü'.repeat(200)}`).funnel)).toBe(
      'Step 1 has a path that is too long.',
    )
    expect(isRunnable(step(`/${'a'.repeat(500)}`))).toBe(true)
  })

  it('run retention over any event or a valid one', () => {
    const retention = { ...emptyInsight(), kind: 'retention' as const }
    expect(isRunnable(retention)).toBe(true)
    expect(isRunnable({ ...retention, event: 'pageview' })).toBe(true)
    expect(isRunnable({ ...retention, event: 'bad name' })).toBe(false)
  })

  it('round-trip saved funnel and retention queries', () => {
    const query = {
      kind: 'funnel' as const,
      steps: [
        { kind: 'page' as const, match: '/' },
        { kind: 'event' as const, match: 'signup' },
      ],
      window_days: 3,
    }
    expect(queryOf(draftOf(query))).toEqual(query)
    expect(draftOf({ kind: 'funnel', steps: query.steps }).funnel.windowDays).toBe(7)
    expect(queryOf(draftOf({ kind: 'retention', event: 'login' }))).toEqual({
      kind: 'retention',
      event: 'login',
    })
  })

  it('keep the event when the kind changes, so it becomes the return event', () => {
    const draft = { ...emptyInsight(), event: 'login' }
    expect(queryOf({ ...draft, kind: 'retention' })).toEqual({ kind: 'retention', event: 'login' })
  })

  it('describe funnels and retention', () => {
    expect(
      describeQuery({
        kind: 'funnel',
        steps: [
          { kind: 'page', match: '/' },
          { kind: 'event', match: 'signup_completed' },
        ],
      }),
    ).toBe('Funnel · Visit / → signup_completed · 7 days')
    expect(describeQuery({ kind: 'retention' })).toBe('Retention · any event')
    expect(describeQuery({ kind: 'retention', event: 'signup' })).toBe('Retention · signup')
  })
})

describe('insight drafts', () => {
  it('need an event for the events kind', () => {
    const draft = emptyInsight()
    expect(isRunnable(draft)).toBe(false)
    expect(isRunnable({ ...draft, kind: 'people' })).toBe(true)
    expect(isRunnable({ ...draft, event: 'signup' })).toBe(true)
    expect(isRunnable({ ...draft, measure: 'lifecycle' })).toBe(true)
  })

  it('leave the event out of a lifecycle over any event, and its breakdown', () => {
    const draft = {
      ...emptyInsight(),
      measure: 'lifecycle' as const,
      breakdownSource: 'property' as const,
      breakdownKey: 'plan',
    }
    expect(queryOf(draft)).toEqual({
      kind: 'events',
      filters: [],
      measure: 'lifecycle',
      breakdown: null,
    })
    expect(queryOf({ ...draft, event: 'signup' }).event).toBe('signup')
    expect(describeQuery(queryOf(draft))).toBe('Lifecycle · any event')
  })

  it('send an interval only for results with time', () => {
    const weekly = { ...emptyInsight(), event: 'signup', interval: 'week' as const }
    expect(queryOf(weekly).interval).toBe('week')
    expect(queryOf({ ...weekly, measure: 'per_user' }).interval).toBeUndefined()
    expect(queryOf({ ...weekly, kind: 'people' }).interval).toBeUndefined()
    expect(queryOf({ ...weekly, interval: '' })).not.toHaveProperty('interval')
    expect(draftOf({ kind: 'events', event: 'signup', interval: 'month' }).interval).toBe('month')
  })

  it('send numbers for gt and lt, text for is as typed, and drop empty filters', () => {
    const draft = {
      ...emptyInsight(),
      event: ' signup ',
      filters: [
        { key: 'seats', op: 'gt' as const, value: ' 3 ' },
        { key: 'plan', op: 'is' as const, value: '2' },
        { key: 'tier', op: 'is_not' as const, value: ' pro ' },
        { key: 'beta', op: 'is_set' as const, value: 'ignored' },
        { key: ' ', op: 'is' as const, value: 'x' },
      ],
    }
    expect(queryOf(draft)).toEqual({
      kind: 'events',
      event: ' signup ',
      measure: 'total',
      breakdown: null,
      filters: [
        { key: 'seats', op: 'gt', value: 3 },
        { key: 'plan', op: 'is', value: '2' },
        { key: 'tier', op: 'is_not', value: ' pro ' },
        { key: 'beta', op: 'is_set' },
      ],
    })
  })

  it('leave out filters that are still being filled in', () => {
    const draft = {
      ...emptyInsight(),
      event: 'e',
      filters: [
        { key: 'seats', op: 'gt' as const, value: '' },
        { key: 'seats', op: 'lt' as const, value: 'many' },
        { key: 'plan', op: 'is' as const, value: ' ' },
        { key: 'plan', op: 'is_not' as const, value: 'free' },
      ],
    }
    expect(queryOf(draft).filters).toEqual([{ key: 'plan', op: 'is_not', value: 'free' }])
  })

  it('leave the breakdown out of a per-user distribution, and use traits for people', () => {
    const base = {
      ...emptyInsight(),
      event: 'e',
      breakdownSource: 'property' as const,
      breakdownKey: 'plan',
    }
    expect(queryOf({ ...base, measure: 'per_user' }).breakdown).toBeNull()
    expect(queryOf({ ...base, kind: 'people' })).toEqual({
      kind: 'people',
      filters: [],
      breakdown: { source: 'trait', key: 'plan' },
    })
  })

  it('round-trip a saved query', () => {
    const query = {
      kind: 'events' as const,
      event: 'workspace_created',
      measure: 'users' as const,
      filters: [{ key: 'n', op: 'gt' as const, value: 2 }],
      breakdown: { source: 'trait' as const, key: 'plan' },
    }
    expect(queryOf(draftOf(query))).toEqual(query)
  })

  it('carry the explorer filter over as is filters', () => {
    const link = linkFromExplorer('signup', ['plan=pro', 'ref=a=b'])
    expect(link).toEqual({ event: 'signup', filter: ['plan=pro', 'ref=a=b'] })
    const draft = draftFromLink(link)
    expect(draft.event).toBe('signup')
    expect(draft.filters).toEqual([
      { key: 'plan', op: 'is', value: 'pro' },
      { key: 'ref', op: 'is', value: 'a=b' },
    ])
    expect(draftFromLink({ filter: 'bad' }).filters).toEqual([])
  })

  it('describe what a query counts', () => {
    expect(describeQuery({ kind: 'people', filters: [{ key: 'a', op: 'is_set' }] })).toBe(
      'People · 1 filter',
    )
    expect(
      describeQuery({
        kind: 'events',
        event: 'signup',
        measure: 'share',
        breakdown: { source: 'property', key: 'plan' },
      }),
    ).toBe('Share of active users · signup · by plan')
  })
})

const NOW = Date.parse('2026-01-10T12:00:00Z')

describe('insight views', () => {
  it('show a share as a percent over time', () => {
    const view = insightView(
      {
        view: 'series',
        measure: 'share',
        interval: 'day',
        value: 0.25,
        active: 40,
        points: [{ start: '2026-01-01T00:00:00Z', value: 0.5 }],
      },
      NOW,
    )
    expect(view.headline).toEqual({ label: 'Share of active users', value: '25%' })
    expect(view.caption).toBe('of 40 active users')
    expect(view.chart?.points[0]?.values).toEqual([50])
  })

  it('list breakdown rows, with not set and the rest last', () => {
    const view = insightView(
      {
        view: 'breakdown',
        measure: 'total',
        value: 12,
        rows: [
          { value: 'pro', result: 6 },
          { value: null, result: 2 },
        ],
        other: { value: null, result: 4 },
      },
      NOW,
    )
    expect(view.bars?.items.map((item) => [item.label, item.value])).toEqual([
      ['pro', 6],
      ['(not set)', 2],
      ['Other', 4],
    ])
  })

  it('label the last per-user bucket as and more', () => {
    const view = insightView(
      {
        view: 'distribution',
        users: 3,
        buckets: [
          { times: 1, or_more: false, users: 2 },
          { times: 5, or_more: true, users: 1 },
        ],
      },
      NOW,
    )
    expect(view.bars?.items.map((item) => item.label)).toEqual(['1 time', '5+ times'])
  })

  it('stop at now and mark the open bucket', () => {
    const points = [
      { start: '2026-01-09T00:00:00Z', value: 3 },
      { start: '2026-01-10T00:00:00Z', value: 1 },
      { start: '2026-01-11T00:00:00Z', value: 0 },
    ]
    const series = {
      view: 'series' as const,
      measure: 'total' as const,
      interval: 'day' as const,
      value: 4,
      points,
    }
    const view = insightView(series, NOW)
    expect(view.chart?.points.map((p) => p.values[0])).toEqual([3, 1])
    expect(view.chart?.partialFrom).toBe(1)
    expect(view.trendValue).toBe(4)
    expect(view.trendMode).toBe('relative')
    // Just after midnight the new day is the open one.
    const next = insightView(series, Date.parse('2026-01-11T00:00:01Z'))
    expect(next.chart?.points).toHaveLength(3)
    expect(next.chart?.partialFrom).toBe(2)
  })

  it('label weeks by their Monday, months by name, and hours over days with the day', () => {
    const series = (interval: 'week' | 'month' | 'hour', starts: string[]) =>
      insightView(
        {
          view: 'series',
          measure: 'total',
          interval,
          value: 0,
          points: starts.map((start) => ({ start, value: 0 })),
        },
        Date.parse('2027-01-01T00:00:00Z'),
      ).chart?.points.map((point) => point.label)
    expect(series('week', ['2025-12-29T00:00:00Z'])).toEqual(['Dec 29'])
    expect(series('month', ['2026-02-01T00:00:00Z'])).toEqual(['Feb 2026'])
    const hours = Array.from({ length: 48 }, (_, n) =>
      new Date(Date.parse('2026-01-01T00:00:00Z') + n * 3_600_000).toISOString(),
    )
    expect(series('hour', hours)?.[25]).toBe('Jan 2 01:00 UTC')
    expect(series('week', ['2025-12-29T00:00:00Z', '2026-01-05T00:00:00Z'])).toEqual([
      'Dec 29, 2025',
      'Jan 5, 2026',
    ])
  })

  it('keep a month open until the next one starts', () => {
    const view = insightView(
      {
        view: 'series',
        measure: 'total',
        interval: 'month',
        value: 1,
        points: [
          { start: '2025-12-01T00:00:00Z', value: 1 },
          { start: '2026-01-01T00:00:00Z', value: 0 },
        ],
      },
      NOW,
    )
    expect(view.chart?.points).toHaveLength(2)
    expect(view.chart?.partialFrom).toBe(1)
  })

  it('mark the first hour open just after midnight', () => {
    const view = insightView(
      {
        view: 'series',
        measure: 'users',
        interval: 'hour',
        value: 1,
        points: [
          { start: '2026-01-10T00:00:00Z', value: 1 },
          { start: '2026-01-10T01:00:00Z', value: 0 },
        ],
      },
      Date.parse('2026-01-10T00:20:00Z'),
    )
    expect(view.chart?.points).toHaveLength(1)
    expect(view.chart?.partialFrom).toBe(0)
  })

  it('leave a past range with nothing open', () => {
    const view = insightView(
      {
        view: 'series',
        measure: 'total',
        interval: 'day',
        value: 1,
        points: [{ start: '2026-01-01T00:00:00Z', value: 1 }],
      },
      NOW,
    )
    expect(view.chart?.partialFrom).toBeUndefined()
  })

  it('compare shares in points', () => {
    const view = insightView(
      { view: 'series', measure: 'share', interval: 'day', value: 0.3, active: 10, points: [] },
      NOW,
    )
    expect(view.trendMode).toBe('points')
    expect(view.chart?.series[0]?.unit).toBe('%')
  })

  it('count people against everyone known', () => {
    const view = insightView({ view: 'count', people: 137, known: 1204 }, NOW)
    expect(view.headline?.value).toBe('137')
    expect(view.caption).toBe('of 1,204 known')
    expect(view.trendValue).toBeUndefined()
  })
})

describe('lifecycle views', () => {
  const lifecycle: InsightResult = {
    view: 'lifecycle',
    interval: 'week',
    value: 3,
    points: [
      { start: '2026-01-05T00:00:00Z', new: 2, returning: 0, resurrected: 0, dormant: 0 },
      { start: '2026-01-12T00:00:00Z', new: 1, returning: 1, resurrected: 1, dormant: 1 },
      { start: '2026-01-19T00:00:00Z', new: 0, returning: 2, resurrected: 0, dormant: null },
    ],
    history_since: '2025-10-24',
  }

  it('stack the states with dormant below zero and none on the open week', () => {
    const view = insightView(lifecycle, Date.parse('2026-01-21T00:00:00Z'))
    expect(view.headline).toEqual({ label: 'Active users', value: '3' })
    expect(view.caption).toBe('3 new')
    expect(view.chart?.stacked).toBe(true)
    expect(view.chart?.series.map((s) => [s.name, s.tone])).toEqual([
      ['New', 'primary'],
      ['Returning', 'primary'],
      ['Resurrected', 'primary'],
      ['Dormant', 'negative'],
    ])
    expect(view.chart?.points.map((p) => p.values)).toEqual([
      [2, 0, 0, 0],
      [1, 1, 1, -1],
      [0, 2, 0, 0],
    ])
    expect(view.chart?.partialFrom).toBe(2)
    expect(view.historySince).toBeTruthy()
    expect(view.historyCut).toBe(false)
    expect(view.missingBefore).toBeUndefined()
    const cut = insightView(
      { ...lifecycle, raw_since: '2025-10-24' },
      Date.parse('2026-01-21T00:00:00Z'),
    )
    expect(cut.historyCut).toBe(true)
    expect(cut.missingBefore).toBeUndefined()
  })

  it('draw over time or as a number, and keep a saved line', () => {
    expect(displayOptions(lifecycle)).toEqual(['time', 'number'])
    expect(resolveDisplay('line', lifecycle)).toBe('time')
    expect(resolveDisplay('bar', lifecycle)).toBe('time')
    expect(resolveDisplay('number', lifecycle)).toBe('number')
  })
})

describe('insight displays', () => {
  const series: InsightResult = {
    view: 'series',
    measure: 'total',
    interval: 'day',
    value: 0,
    points: [],
  }
  const events: InsightResult = {
    view: 'breakdown',
    measure: 'total',
    value: 0,
    rows: [],
    interval: 'day',
  }
  const people: InsightResult = { view: 'breakdown', value: 0, active: 0, rows: [] }
  const distribution: InsightResult = { view: 'distribution', users: 0, buckets: [] }
  const count: InsightResult = { view: 'count', people: 0, known: 0 }

  it('offer what each result can draw, default first', () => {
    expect(displayOptions(series)).toEqual(['line', 'bar', 'number'])
    expect(displayOptions(events)).toEqual(['list', 'time', 'number'])
    expect(displayOptions(people)).toEqual(['list', 'number'])
    expect(displayOptions(count)).toEqual(['number'])
  })

  it('draw the saved choice when the result can, else the default', () => {
    expect(resolveDisplay('auto', series)).toBe('line')
    expect(resolveDisplay('bar', series)).toBe('bar')
    expect(resolveDisplay('number', events)).toBe('number')
    expect(resolveDisplay('bar', events)).toBe('list')
    expect(resolveDisplay('auto', events)).toBe('list')
    expect(resolveDisplay('line', events)).toBe('time')
    expect(resolveDisplay('line', people)).toBe('list')
    expect(resolveDisplay('line', distribution)).toBe('list')
    expect(resolveDisplay('line', count)).toBe('number')
  })

  it('store a ranked list as bar and over time as line', () => {
    expect(storedDisplay('list')).toBe('bar')
    expect(storedDisplay('time')).toBe('line')
    expect(storedDisplay('number')).toBe('number')
  })

  it('note current traits only for an events breakdown by trait', () => {
    const by = (source: 'trait' | 'property') => ({ source, key: 'plan' })
    expect(usesCurrentTraits({ kind: 'events', event: 'e', breakdown: by('trait') })).toBe(true)
    expect(usesCurrentTraits({ kind: 'events', event: 'e', breakdown: by('property') })).toBe(false)
    expect(usesCurrentTraits({ kind: 'people', breakdown: by('trait') })).toBe(false)
  })
})

describe('breakdown over time', () => {
  const day = (d: number) => `2026-01-${String(d).padStart(2, '0')}T00:00:00Z`
  const points = (...values: number[]) => values.map((value, i) => ({ start: day(i + 9), value }))
  type Breakdown = Extract<InsightResult, { view: 'breakdown' }>
  const result = (measure: 'total' | 'share'): Breakdown => ({
    view: 'breakdown',
    measure,
    value: 10,
    interval: 'day',
    rows: [
      { value: 'pro', result: 6, points: points(2, 4, 0) },
      { value: null, result: 1, points: points(1, 0, 0) },
    ],
    other: { value: null, result: 3, points: points(1, 2, 0) },
  })

  it('draws a series per value, then Other, cut at now and stacked for totals', () => {
    const chart = insightView(result('total'), NOW).chart
    expect(chart?.stacked).toBe(true)
    expect(chart?.series.map((s) => [s.key, s.name, s.tone])).toEqual([
      ['v:pro', 'pro', 'primary'],
      ['unset', '(not set)', 'unset'],
      ['other', 'Other', 'other'],
    ])
    // Jan 11 starts after NOW, Jan 10 is still open.
    expect(chart?.points.map((p) => p.values)).toEqual([
      [2, 1, 1],
      [4, 0, 2],
    ])
    expect(chart?.partialFrom).toBe(1)
  })

  it('draws shares as percent lines', () => {
    const chart = insightView(
      { ...result('share'), rows: [{ value: 'pro', result: 0.5, points: points(0.25, 0.5) }] },
      NOW,
    ).chart
    expect(chart?.stacked).toBe(false)
    expect(chart?.series[0]?.unit).toBe('%')
    expect(chart?.points[0]?.values[0]).toBe(25)
  })

  it('draws an empty chart when nothing matched', () => {
    const empty = insightView({ ...result('total'), rows: [], other: undefined }, NOW)
    expect(empty.chart).toEqual({ series: [], points: [], stacked: true })
  })

  it('has no chart for a people breakdown', () => {
    const view = insightView({ view: 'breakdown', value: 2, active: 4, rows: [] }, NOW)
    expect(view.chart).toBeUndefined()
    expect(view.bars).toBeDefined()
  })
})

describe('funnel and retention views', () => {
  const funnel: InsightResult = {
    view: 'funnel',
    window_days: 7,
    raw_since: '2026-01-05',
    steps: [
      { step: { kind: 'page', match: '/' }, people: 1204, from_previous: 1, from_first: 1 },
      {
        step: { kind: 'event', match: 'signup' },
        people: 300,
        from_previous: 0.25,
        from_first: 0.25,
      },
    ],
  }
  const retention: InsightResult = {
    view: 'retention',
    history_since: '2025-10-01',
    cohorts: [{ week: '2026-01-05', people: 4, weeks: [1, 0.5, null] }],
  }

  it('draw a funnel with no headline, entries in the caption and no lifetime advice', () => {
    const view = insightView(funnel, NOW)
    expect(view.headline).toBeUndefined()
    expect(view.caption).toBe('1,204 entered')
    expect(view.funnel).toBe(funnel.steps)
    expect(view.missingBefore).toBe(formatUtcDay('2026-01-05'))
    expect(view.lifetimeHint).toBeUndefined()
    expect(view.trendValue).toBeUndefined()
    expect(insightView({ ...funnel, steps: [] }, NOW).caption).toBeUndefined()
  })

  it('draw retention cohorts with the history they read', () => {
    const view = insightView(retention, NOW)
    expect(view.headline).toBeUndefined()
    expect(view.caption).toBe('1 cohort')
    expect(view.cohorts).toBe(retention.cohorts)
    expect(view.historySince).toBe(formatUtcDay('2025-10-01'))
    expect(view.missingBefore).toBeUndefined()
  })

  it('draw each one way only, and store no choice for it', () => {
    expect(displayOptions(funnel)).toEqual(['funnel'])
    expect(displayOptions(retention)).toEqual(['table'])
    expect(resolveDisplay('number', funnel)).toBe('funnel')
    expect(resolveDisplay('bar', funnel)).toBe('funnel')
    expect(resolveDisplay('line', retention)).toBe('table')
    expect(storedDisplay('funnel')).toBe('auto')
    expect(storedDisplay('table')).toBe('auto')
  })

  it('keep the lifetime advice for events views', () => {
    const series: InsightResult = {
      view: 'series',
      measure: 'total',
      interval: 'day',
      value: 0,
      points: [],
      raw_since: '2026-01-05',
    }
    expect(insightView(series, NOW).lifetimeHint).toBe(true)
  })
})

describe('filter comparisons', () => {
  const values = (ops: { value: string }[]) => ops.map((o) => o.value)

  it('offer gt and lt for new choices only when the key has numbers', () => {
    expect(values(opsForChoice(['string'], ['is']))).toEqual(['is', 'is_not', 'is_set'])
    expect(values(opsForChoice(['string', 'number'], ['is']))).toContain('gt')
    expect(values(opsForChoice(undefined, ['is']))).toContain('lt')
  })

  it('keep the saved op and the current choice even when the key types rule them out', () => {
    expect(values(opsForChoice(['string'], ['gt', 'is']))).toEqual(['is', 'is_not', 'gt', 'is_set'])
    expect(values(opsForChoice(['boolean'], ['is', 'lt']))).toContain('lt')
  })
})

describe('breakdown choices', () => {
  it('read a listed choice with its source', () => {
    expect(breakdownOfChoice('trait:plan', 'events')).toEqual({
      breakdownSource: 'trait',
      breakdownKey: 'plan',
    })
    expect(breakdownOfChoice('property:a:b', 'events')).toEqual({
      breakdownSource: 'property',
      breakdownKey: 'a:b',
    })
  })

  it("map a key typed by hand to the kind's source", () => {
    expect(breakdownOfChoice('utm_source', 'events')).toEqual({
      breakdownSource: 'property',
      breakdownKey: 'utm_source',
    })
    expect(breakdownOfChoice('team:size', 'people')).toEqual({
      breakdownSource: 'trait',
      breakdownKey: 'team:size',
    })
  })

  it('clear the breakdown for None', () => {
    expect(breakdownOfChoice('', 'events')).toEqual({ breakdownSource: '', breakdownKey: '' })
  })
})
