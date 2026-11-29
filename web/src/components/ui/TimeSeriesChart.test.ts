import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'

import TimeSeriesChart from './TimeSeriesChart.vue'

const series = [
  { name: 'Visitors', tone: 'primary' as const },
  { name: 'Previous', tone: 'muted' as const },
]
const points = [
  { t: '2026-03-13', label: 'Mar 13', values: [10, 8] },
  { t: '2026-03-14', label: 'Mar 14', values: [40, 12] },
  { t: '2026-03-15', label: 'Mar 15', values: [25, 30] },
]

describe('TimeSeriesChart', () => {
  it('draws a line per series, an area for the first, and round y ticks', () => {
    const wrapper = mount(TimeSeriesChart, { props: { points, series } })
    const svg = wrapper.get('svg[role="img"]')
    expect(svg.attributes('aria-label')).toBe(
      'Visitors and Previous from Mar 13 to Mar 15. Visitors total 75, Previous total 50.',
    )
    expect(wrapper.findAll('path.stroke-chart-1')).toHaveLength(1)
    const muted = wrapper.get('path.stroke-base-content\\/40')
    expect(muted.attributes('stroke-dasharray')).toBe('4 4')
    expect(wrapper.findAll('path.fill-chart-1\\/10')).toHaveLength(1)
    const yLabels = wrapper.findAll('g > g > text').map((t) => t.text())
    expect(yLabels).toEqual(['0', '20', '40'])
  })

  it('gives each solid series the next chart color, skipping muted ones', () => {
    const wrapper = mount(TimeSeriesChart, {
      props: {
        points: points.map((p) => ({ ...p, values: [...p.values, 1] })),
        series: [
          { name: 'A', tone: 'primary' as const },
          { name: 'Previous', tone: 'muted' as const },
          { name: 'B', tone: 'primary' as const },
        ],
      },
    })
    const lines = wrapper.findAll('path[fill="none"]').map((p) => p.classes())
    expect(lines[0]).toContain('stroke-chart-1')
    expect(lines[1]).toContain('stroke-base-content/40')
    expect(lines[2]).toContain('stroke-chart-2')
  })

  it('has a hidden data table', () => {
    const wrapper = mount(TimeSeriesChart, { props: { points, series } })
    // sr-only must sit on a wrapper: on the table itself it keeps the
    // table's full height and stretches the page.
    expect(wrapper.find('table.sr-only').exists()).toBe(false)
    const rows = wrapper
      .findAll('div.sr-only > table tbody tr')
      .map((r) => r.findAll('th, td').map((c) => c.text()))
    expect(rows).toEqual([
      ['Mar 13', '10', '8'],
      ['Mar 14', '40', '12'],
      ['Mar 15', '25', '30'],
    ])
  })

  it('moves between points with the arrow keys', async () => {
    const wrapper = mount(TimeSeriesChart, { props: { points, series } })
    const svg = wrapper.get('svg')
    const live = () => wrapper.get('[aria-live="polite"]').text()
    expect(svg.attributes('tabindex')).toBe('0')
    await svg.trigger('focus')
    expect(live()).toBe('Mar 15: Visitors 25, Previous 30')
    await svg.trigger('keydown', { key: 'ArrowLeft' })
    expect(live()).toBe('Mar 14: Visitors 40, Previous 12')
    expect(wrapper.get('foreignObject').text()).toContain('Mar 14')
    await svg.trigger('keydown', { key: 'Home' })
    await svg.trigger('keydown', { key: 'ArrowLeft' })
    expect(live()).toBe('Mar 13: Visitors 10, Previous 8')
    await svg.trigger('keydown', { key: 'Escape' })
    expect(live()).toBe('')
    expect(wrapper.find('foreignObject').exists()).toBe(false)
  })

  it('draws smooth lines', () => {
    const wrapper = mount(TimeSeriesChart, { props: { points, series } })
    const d = wrapper.get('path.stroke-chart-1').attributes('d') ?? ''
    expect(d).toMatch(/^M[\d.]+,[\d.]+ C/)
    expect(d).not.toContain('L')
  })

  it('dots the line from the point before the unfinished bucket', () => {
    const wrapper = mount(TimeSeriesChart, { props: { points, series, partialFrom: 2 } })
    const parts = wrapper
      .findAll('path.stroke-chart-1')
      .map((p) => [p.attributes('data-part'), p.attributes('stroke-dasharray')])
    expect(parts).toEqual([
      ['solid', undefined],
      ['partial', '1 4'],
    ])
    const muted = wrapper
      .findAll('path.stroke-base-content\\/40')
      .map((p) => p.attributes('stroke-dasharray'))
    // The previous period has ended, so it stays dashed to the end.
    expect(muted).toEqual(['4 4'])
  })

  it('dots the whole line when the first bucket is unfinished', () => {
    const wrapper = mount(TimeSeriesChart, { props: { points, series, partialFrom: 0 } })
    expect(wrapper.findAll('path.stroke-chart-1').map((p) => p.attributes('data-part'))).toEqual([
      'partial',
    ])
  })

  it('draws a lone point as a dot', () => {
    const wrapper = mount(TimeSeriesChart, {
      props: { points: points.slice(0, 1), series: series.slice(0, 1) },
    })
    expect(wrapper.find('path.stroke-chart-1').exists()).toBe(false)
    expect(wrapper.find('circle.fill-chart-1').exists()).toBe(true)
  })

  it('draws bars with value badges and a hatched unfinished bar', () => {
    const wrapper = mount(TimeSeriesChart, {
      props: {
        points,
        series: [{ name: 'Share', tone: 'primary' as const, unit: '%' }],
        kind: 'bar',
        partialFrom: 2,
      },
    })
    const bars = wrapper.findAll('svg path[d^="M"]')
    expect(bars).toHaveLength(3)
    expect(bars.slice(0, 2).every((b) => b.classes('fill-chart-1'))).toBe(true)
    const patternId = wrapper.get('pattern').attributes('id')
    expect(bars[2]?.attributes('fill')).toBe(`url(#${patternId})`)
    expect(wrapper.findAll('foreignObject span').map((b) => b.text())).toEqual([
      '10%',
      '40%',
      '25%',
    ])
    expect(wrapper.find('path[fill="none"]').exists()).toBe(false)
  })

  it('leaves badges off bars too narrow for them', () => {
    const many = Array.from({ length: 40 }, (_, i) => ({
      t: String(i),
      label: String(i),
      values: [i + 1],
    }))
    const wrapper = mount(TimeSeriesChart, {
      props: { points: many, series: series.slice(0, 1), kind: 'bar' },
    })
    expect(wrapper.findAll('svg path[d^="M"]')).toHaveLength(40)
    expect(wrapper.find('foreignObject').exists()).toBe(false)
  })

  it('writes the unit after values', async () => {
    const wrapper = mount(TimeSeriesChart, {
      props: { points, series: [{ name: 'Share', tone: 'primary' as const, unit: '%' }] },
    })
    await wrapper.get('svg').trigger('focus')
    expect(wrapper.get('[aria-live="polite"]').text()).toBe('Mar 15: Share 25%')
  })

  const plans = [
    { key: '0:pro', name: 'pro', tone: 'primary' as const },
    { key: '1:free', name: 'free', tone: 'primary' as const },
    { key: 'other', name: 'Other', tone: 'other' as const },
  ]
  const stacked = [
    { t: '2026-03-13', label: 'Mar 13', values: [10, 20, 5] },
    { t: '2026-03-14', label: 'Mar 14', values: [30, 0, 10] },
  ]

  it('stacks segments in series order and scales to the stacked total', () => {
    const wrapper = mount(TimeSeriesChart, {
      props: { points: stacked, series: plans, kind: 'stacked', legend: 'side' },
    })
    const bars = wrapper.findAll('[data-part="stack"]')
    expect(bars.map((b) => b.findAll('[data-part="segment"]').length)).toEqual([3, 2])
    const first = bars[0]?.findAll('[data-part="segment"]') ?? []
    expect(first.map((p) => p.classes()[0])).toEqual([
      'fill-chart-1',
      'fill-chart-2',
      'fill-base-content/45',
    ])
    const yLabels = wrapper.findAll('g > g > text').map((t) => t.text())
    expect(yLabels.at(-1)).toBe('40')
    expect(wrapper.find('path[fill="none"]').exists()).toBe(false)
  })

  it('badges only the stacked bar under the pointer, with its total', async () => {
    const wrapper = mount(TimeSeriesChart, {
      props: { points: stacked, series: plans, kind: 'stacked' },
    })
    expect(wrapper.find('[data-part="badge"]').exists()).toBe(false)
    await wrapper.get('svg').trigger('focus')
    expect(wrapper.get('[data-part="badge"]').text()).toBe('40')
    expect(wrapper.findAll('foreignObject').at(-1)?.text() ?? '').toContain('Total')
  })

  it('stacks negative values down from the zero line in the negative tone', async () => {
    const states = [
      { name: 'New', tone: 'primary' as const },
      { name: 'Returning', tone: 'primary' as const },
      { name: 'Dormant', tone: 'negative' as const },
    ]
    const wrapper = mount(TimeSeriesChart, {
      props: {
        points: [{ t: '2026-03-09', label: 'Mar 9', values: [4, 2, -3] }],
        series: states,
        kind: 'stacked',
      },
    })
    const yLabels = wrapper.findAll('g > g > text').map((t) => t.text())
    expect(yLabels[0]).toBe('-4')
    expect(yLabels.at(-1)).toBe('6')
    const zero = Number(
      wrapper
        .findAll('g > g > line')
        .find((line) => line.attributes('stroke-dasharray') === undefined)
        ?.attributes('y1'),
    )
    const segments = wrapper.findAll('[data-part="segment"]')
    expect(segments.map((p) => p.classes()[0])).toEqual([
      'fill-chart-1',
      'fill-chart-2',
      'fill-error',
    ])
    // A bar path starts at its bottom-left corner: `M x,bottom V top ...`.
    const [, bottom, top] =
      /^M[\d.]+,([\d.]+) V([\d.]+)/.exec(segments[2]?.attributes('d') ?? '') ?? []
    expect(Number(top)).toBeCloseTo(zero)
    expect(Number(bottom)).toBeGreaterThan(zero)
    await wrapper.get('svg').trigger('focus')
    expect(wrapper.get('[data-part="badge"]').text()).toBe('6')
    const tooltip = wrapper.findAll('foreignObject').at(-1)?.text() ?? ''
    expect(tooltip).toMatch(/Total\s*6/)
    expect(tooltip).toContain('-3')
  })

  it('keeps square corners on a bar with only negative values', () => {
    const wrapper = mount(TimeSeriesChart, {
      props: {
        points: [{ t: '2026-03-09', label: 'Mar 9', values: [0, -5] }],
        series: [
          { name: 'New', tone: 'primary' as const },
          { name: 'Dormant', tone: 'negative' as const },
        ],
        kind: 'stacked',
        partialFrom: 0,
      },
    })
    const paths = wrapper.findAll('path').map((p) => p.attributes('d') ?? '')
    const bars = paths.filter((d) => d.startsWith('M') && d.endsWith('Z'))
    expect(bars.length).toBeGreaterThan(0)
    // A square corner runs its first `V` up to the same y as the curve's control point.
    for (const d of bars) {
      const [, v, q] = /V([\d.]+) Q[\d.]+,([\d.]+)/.exec(d) ?? []
      expect(v).toBe(q)
    }
  })

  it('stripes the unfinished stacked bar over its own colors', () => {
    const wrapper = mount(TimeSeriesChart, {
      props: { points: stacked, series: plans, kind: 'stacked', partialFrom: 1 },
    })
    const id = wrapper.get('pattern').attributes('id')
    const bars = wrapper.findAll('[data-part="stack"]')
    expect(bars[0]?.find(`path[fill="url(#${id})"]`).exists()).toBe(false)
    expect(bars[1]?.find(`path[fill="url(#${id})"]`).exists()).toBe(true)
    expect(bars[1]?.findAll('[data-part="segment"]')[0]?.classes()).toContain('fill-chart-1')
  })

  it('hides a series from the legend, rescales, and keeps one shown', async () => {
    const wrapper = mount(TimeSeriesChart, {
      props: { points: stacked, series: plans, kind: 'stacked', legend: 'side' },
    })
    const buttons = () => wrapper.findAll('ul[aria-label="Series"] button')
    expect(buttons().map((b) => b.attributes('aria-pressed'))).toEqual(['true', 'true', 'true'])
    await buttons()[1]?.trigger('click')
    await buttons()[2]?.trigger('click')
    expect(buttons().map((b) => b.attributes('aria-pressed'))).toEqual(['true', 'false', 'false'])
    expect(
      wrapper
        .findAll('g > g > text')
        .map((t) => t.text())
        .at(-1),
    ).toBe('30')
    await buttons()[0]?.trigger('click')
    expect(buttons()[0]?.attributes('aria-pressed')).toBe('true')
    // The table still lists every series.
    expect(wrapper.findAll('div.sr-only th[scope="col"]')).toHaveLength(4)
  })

  it('keeps hidden series across new arrays of the same series', async () => {
    const wrapper = mount(TimeSeriesChart, {
      props: { points: stacked, series: plans, kind: 'stacked', legend: 'side' },
    })
    await wrapper.findAll('ul[aria-label="Series"] button')[1]?.trigger('click')
    await wrapper.setProps({ series: plans.map((s) => ({ ...s })) })
    const pressed = () =>
      wrapper.findAll('ul[aria-label="Series"] button').map((b) => b.attributes('aria-pressed'))
    expect(pressed()).toEqual(['true', 'false', 'true'])
    await wrapper.setProps({ series: plans.slice(0, 2) })
    expect(pressed()).toEqual(['true', 'true'])
  })

  it('draws no area under several lines', () => {
    const wrapper = mount(TimeSeriesChart, {
      props: { points: stacked, series: plans, legend: 'side' },
    })
    expect(wrapper.findAll('path[fill="none"]')).toHaveLength(3)
    expect(wrapper.find('path.fill-chart-1\\/10').exists()).toBe(false)
  })

  it('lists the largest eight series in the tooltip', async () => {
    const many = Array.from({ length: 11 }, (_, i) => ({
      key: String(i),
      name: `v${i}`,
      tone: 'primary' as const,
    }))
    const wrapper = mount(TimeSeriesChart, {
      props: {
        points: [{ t: 'a', label: 'A', values: many.map((_, i) => i + 1) }],
        series: many,
        kind: 'stacked',
      },
    })
    await wrapper.get('svg').trigger('focus')
    const tooltip = wrapper.findAll('foreignObject').at(-1)?.text() ?? ''
    expect(tooltip).toContain('v10')
    expect(tooltip).not.toContain('v2 ')
    expect(tooltip).toContain('3 more')
    expect(tooltip).toContain('66')
  })

  it('shows a flat baseline and a message without data', () => {
    const wrapper = mount(TimeSeriesChart, { props: { points: [], series } })
    expect(wrapper.text()).toContain('No data for this range')
    expect(wrapper.findAll('line')).toHaveLength(1)
    expect(wrapper.find('path').exists()).toBe(false)
    expect(wrapper.get('svg').attributes('tabindex')).toBeUndefined()
  })
})
