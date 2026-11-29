import { mount, RouterLinkStub } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'

import type { InsightResult } from '@/queries/analytics'

import InsightResultView from './InsightResultView.vue'

const series: InsightResult = {
  view: 'series',
  measure: 'users',
  interval: 'day',
  value: 101,
  points: [
    { start: '2026-01-01T00:00:00Z', value: 60 },
    { start: '2026-01-02T00:00:00Z', value: 41 },
  ],
}

interface ViewProps {
  result: InsightResult
  compact?: boolean
  display?: 'auto' | 'line' | 'bar' | 'number'
  currentTraits?: boolean
}

function compared(result: InsightResult, value: number | null): InsightResult {
  return { ...result, previous: { from: '2025-12-30', to: '2025-12-31', value } } as InsightResult
}

function mountView(props: ViewProps) {
  return mount(InsightResultView, {
    props: { loading: false, error: null, ...props },
    global: { stubs: { RouterLink: RouterLinkStub } },
  })
}

const funnel: InsightResult = {
  view: 'funnel',
  window_days: 7,
  steps: [
    { step: { kind: 'page', match: '/' }, people: 40, from_previous: 1, from_first: 1 },
    { step: { kind: 'event', match: 'signup' }, people: 10, from_previous: 0.25, from_first: 0.25 },
  ],
}

const retention: InsightResult = {
  view: 'retention',
  history_since: '2025-10-01',
  raw_since: '2025-10-01',
  cohorts: [{ week: '2025-12-29', people: 4, weeks: [1, 0.5, 0.25] }],
}

describe('InsightResultView', () => {
  it('draws a funnel without drop-off links, whatever display was saved', () => {
    const wrapper = mountView({ result: funnel, display: 'number' })
    expect(wrapper.text()).toContain('40 entered')
    expect(wrapper.find('[data-part="chip"]').exists()).toBe(true)
    expect(wrapper.findAllComponents(RouterLinkStub)).toHaveLength(0)
    expect(wrapper.find('a').exists()).toBe(false)
  })

  it('draws retention as the cohort table with the mean row and its history note', () => {
    const wrapper = mountView({ result: retention })
    expect(wrapper.text()).toContain('All cohorts')
    expect(wrapper.text()).toContain('First seen means no activity since')
    expect(wrapper.text()).toContain('so earlier days have no data.')
    expect(wrapper.text()).not.toContain('People insight')
  })

  it('leaves the caption and notes out of a compact tile', () => {
    const wrapper = mountView({ result: funnel, compact: true })
    expect(wrapper.text()).not.toContain('40 entered')
    const table = mountView({ result: retention, compact: true })
    expect(table.text()).toContain('All cohorts')
    expect(table.text()).not.toContain('First seen means')
  })

  it('draws a series as a line under its headline', () => {
    const wrapper = mountView({ result: series })
    expect(wrapper.text()).toContain('101')
    expect(wrapper.find('path[fill="none"]').exists()).toBe(true)
  })

  it('drops the headline over a chart on a compact tile', () => {
    const wrapper = mountView({ result: series, compact: true, display: 'bar' })
    expect(wrapper.text()).not.toContain('101')
    expect(wrapper.find('path[fill="none"]').exists()).toBe(false)
  })

  it('shows the number with its change from the previous period', () => {
    const wrapper = mountView({ result: compared(series, 125), display: 'number' })
    expect(wrapper.find('svg[role="img"]').exists()).toBe(false)
    const trend = wrapper.get('[data-trend]')
    expect(trend.classes()).toContain('text-error')
    expect(trend.text()).toContain('Down 19.2% from the previous period')
    expect(trend.get('.sr-only').text()).toBe('down 19.2% from the previous period')
  })

  it('says new when the previous period had none', () => {
    const wrapper = mountView({ result: compared(series, 0), display: 'number' })
    expect(wrapper.get('[data-trend]').text()).toContain('New this period')
  })

  it('compares a share in points', () => {
    const share: InsightResult = { ...series, measure: 'share', value: 0.25, active: 40 }
    const wrapper = mountView({ result: compared(share, 0.2), display: 'number' })
    expect(wrapper.get('[data-trend]').text()).toContain('Up 5 pts from the previous period')
  })

  it('shows the number alone without a previous value', () => {
    const wrapper = mountView({ result: series, display: 'number' })
    expect(wrapper.text()).toContain('101')
    expect(wrapper.find('[data-trend]').exists()).toBe(false)
  })

  it('shows no change when the previous period starts before raw retention', () => {
    const wrapper = mountView({ result: compared(series, null), display: 'number' })
    expect(wrapper.text()).toContain('101')
    expect(wrapper.find('[data-trend]').exists()).toBe(false)
  })

  it('draws a saved line on a breakdown without time as its list', () => {
    const breakdown: InsightResult = {
      view: 'breakdown',
      measure: 'total',
      value: 3,
      rows: [{ value: 'pro', result: 3 }],
    }
    const wrapper = mountView({ result: breakdown, display: 'line' })
    expect(wrapper.text()).toContain('pro')
    expect(wrapper.find('svg[role="img"]').exists()).toBe(false)
  })

  const overTime: InsightResult = {
    view: 'breakdown',
    measure: 'total',
    value: 5,
    interval: 'day',
    rows: [
      {
        value: 'pro',
        result: 5,
        points: [
          { start: '2026-01-01T00:00:00Z', value: 2 },
          { start: '2026-01-02T00:00:00Z', value: 3 },
        ],
      },
    ],
  }

  it('draws a breakdown as its list by default, with the headline on a tile', () => {
    const wrapper = mountView({ result: overTime, compact: true })
    expect(wrapper.text()).toContain('pro')
    expect(wrapper.text()).toContain('5')
    expect(wrapper.find('svg[role="img"]').exists()).toBe(false)
  })

  it('draws a saved line on an events breakdown as stacked bars with a legend', () => {
    const wrapper = mountView({ result: overTime, display: 'line', currentTraits: true })
    expect(wrapper.findAll('[data-part="stack"]')).toHaveLength(2)
    expect(wrapper.find('progress').exists()).toBe(false)
    expect(wrapper.text()).toContain('Uses current trait values.')
  })

  it('leaves the trait note off property breakdowns', () => {
    const wrapper = mountView({ result: overTime, display: 'line' })
    expect(wrapper.text()).not.toContain('current trait')
  })
})
