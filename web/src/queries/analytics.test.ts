import { PiniaColada } from '@pinia/colada'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, h, ref } from 'vue'

import {
  analyticsEventsRecent,
  analyticsSchemaEvents,
  analyticsSchemaValues,
} from '@/api/gen/sdk.gen'

import {
  eventOptions,
  fitInterval,
  useRecentEvents,
  useSchemaEvents,
  useSchemaValues,
} from './analytics'

vi.mock('@/api/gen/sdk.gen', async (original) => ({
  ...(await original<typeof import('@/api/gen/sdk.gen')>()),
  analyticsSchemaEvents: vi.fn(async () => ({
    data: { items: [{ name: 'pageview', events: 9, users: 3, last_seen: '' }], sampled: false },
  })),
  analyticsSchemaValues: vi.fn(async () => ({ data: { items: [], sampled: false } })),
  analyticsEventsRecent: vi.fn(),
}))

function harness(setup: () => unknown) {
  return defineComponent({
    setup() {
      setup()
      return () => h('div')
    },
  })
}

describe('schema queries', () => {
  beforeEach(() => vi.mocked(analyticsSchemaEvents).mockClear())

  it('asks once a minute for the same lookup', async () => {
    // One pinia for both mounts, so they share the query cache like two
    // pickers on one page.
    const global = { plugins: [createPinia(), PiniaColada] }
    const lookup = () =>
      useSchemaEvents('w1', 'p1', { from: '2026-01-01', to: '2026-01-30', q: 'sign' })
    mount(harness(lookup), { global })
    await flushPromises()
    mount(harness(lookup), { global })
    await flushPromises()
    expect(analyticsSchemaEvents).toHaveBeenCalledTimes(1)
    expect(vi.mocked(analyticsSchemaEvents).mock.calls[0]?.[0]).toMatchObject({
      path: { workspace_id: 'w1' },
      query: { project_id: 'p1', from: '2026-01-01', to: '2026-01-30', q: 'sign' },
    })
  })

  it('waits for a key before asking for values', async () => {
    mount(
      harness(() => useSchemaValues('w1', 'p1', { source: 'property', key: '' })),
      { global: { plugins: [createPinia(), PiniaColada] } },
    )
    await flushPromises()
    expect(analyticsSchemaValues).not.toHaveBeenCalled()
  })

  it('groups page views ahead of custom events', () => {
    const at = '2026-01-01T00:00:00Z'
    expect(
      eventOptions([
        { name: 'signup', events: 5, users: 2, last_seen: at },
        { name: 'pageview', events: 9, users: 3, last_seen: at },
      ]),
    ).toEqual([
      { value: 'pageview', count: 9, group: 'Page views' },
      { value: 'signup', count: 5, group: 'Custom events' },
    ])
  })
})

describe('recent events', () => {
  function event(id: number) {
    return {
      id,
      ts: '2026-01-01T00:00:00Z',
      name: 'pageview',
      props: {},
      source: 'web',
    }
  }

  it("pages with the last page's cursor and stops on the last page", async () => {
    vi.mocked(analyticsEventsRecent)
      .mockResolvedValueOnce({ data: { items: [event(9), event(8)], next_before: 8 } } as never)
      .mockResolvedValueOnce({ data: { items: [event(7)], next_before: null } } as never)
    let recent: ReturnType<typeof useRecentEvents> | undefined
    mount(
      harness(() => {
        recent = useRecentEvents(
          'w1',
          'p1',
          { from: '2026-01-01', to: '2026-01-02' },
          {
            name: null,
            props: ['plan=pro'],
          },
        )
      }),
      { global: { plugins: [createPinia(), PiniaColada] } },
    )
    await flushPromises()
    expect(recent?.hasNextPage.value).toBe(true)
    await recent?.loadNextPage()
    await flushPromises()
    expect(recent?.items.value.map((e) => e.id)).toEqual([9, 8, 7])
    expect(recent?.hasNextPage.value).toBe(false)
    const calls = vi.mocked(analyticsEventsRecent).mock.calls.map((call) => call[0].query)
    expect(calls[0]).toMatchObject({ project_id: 'p1', props: ['plan=pro'], limit: 50 })
    expect(calls[0]?.before).toBeUndefined()
    expect(calls[1]).toMatchObject({ before: 8 })
  })
  it('starts from the first page when the filter changes', async () => {
    vi.mocked(analyticsEventsRecent)
      .mockReset()
      .mockResolvedValueOnce({ data: { items: [event(9)], next_before: 9 } } as never)
      .mockResolvedValueOnce({ data: { items: [event(8)], next_before: null } } as never)
      .mockResolvedValueOnce({ data: { items: [event(5)], next_before: null } } as never)
    const filter = ref({ name: null as string | null, props: [] as string[] })
    let recent: ReturnType<typeof useRecentEvents> | undefined
    mount(
      harness(() => {
        recent = useRecentEvents('w1', 'p1', { from: '2026-01-01', to: '2026-01-02' }, filter)
      }),
      { global: { plugins: [createPinia(), PiniaColada] } },
    )
    await flushPromises()
    await recent?.loadNextPage()
    await flushPromises()
    filter.value = { name: 'signup', props: [] }
    await flushPromises()
    expect(recent?.items.value.map((e) => e.id)).toEqual([5])
    const last = vi.mocked(analyticsEventsRecent).mock.calls.at(-1)?.[0].query
    expect(last).toMatchObject({ name: 'signup' })
    expect(last?.before).toBeUndefined()
  })
})

describe('fitInterval', () => {
  const hourly = { kind: 'events' as const, event: 'signup', interval: 'hour' as const }

  it('keeps hours up to 7 days and lets the server pick on longer ranges', () => {
    expect(fitInterval(hourly, { from: '2026-01-01', to: '2026-01-07' })).toBe(hourly)
    expect(fitInterval(hourly, { from: '2026-01-01', to: '2026-01-08' })).toEqual({
      kind: 'events',
      event: 'signup',
    })
  })

  it('keeps every other interval', () => {
    const weekly = { ...hourly, interval: 'week' as const }
    expect(fitInterval(weekly, { from: '2026-01-01', to: '2026-12-31' })).toBe(weekly)
  })
})
