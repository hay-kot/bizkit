import { PiniaColada } from '@pinia/colada'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'

import Select from '@/components/ui/Select.vue'

import AddToDashboardPanel from './AddToDashboardPanel.vue'

const api = vi.hoisted(() => ({ list: vi.fn(), update: vi.fn(), create: vi.fn() }))

vi.mock('@/api/gen/sdk.gen', async (original) => ({
  ...(await original<typeof import('@/api/gen/sdk.gen')>()),
  analyticsDashboardsList: api.list,
  analyticsDashboardsUpdate: api.update,
  analyticsDashboardsCreate: api.create,
}))

const tile = (n: number) => ({ insight_id: `i${n}`, width: 6 })
const board = (id: string, tiles: number) => ({
  id,
  name: id,
  project_id: 'p1',
  tiles: Array.from({ length: tiles }, (_, n) => tile(n)),
})

beforeEach(() => {
  api.list.mockResolvedValue({
    data: { items: [board('holds', 1), board('full', 20), board('open', 2)] },
  } as never)
  api.update.mockReset()
})

function render(props: Record<string, unknown> = {}) {
  return mount(AddToDashboardPanel, {
    props: {
      workspaceId: 'w1',
      projectId: 'p1',
      open: true,
      hide: ['holds'],
      insight: async () => 'new',
      ...props,
    },
    global: { plugins: [createPinia(), PiniaColada], stubs: { teleport: true } },
  })
}

async function opened(wrapper: ReturnType<typeof render>) {
  await flushPromises()
  // The panel picks its first dashboard when it opens, so open it once the list is in.
  await wrapper.setProps({ open: false })
  await wrapper.setProps({ open: true })
}

describe('AddToDashboardPanel', () => {
  it('leaves out dashboards that hold the insight or are full', async () => {
    const wrapper = render()
    await opened(wrapper)
    const select = wrapper.getComponent(Select).props() as {
      options: { value: string }[]
      modelValue: string
    }
    expect(select.options.map((o) => o.value)).toEqual(['open', '__new__'])
    expect(select.modelValue).toBe('open')
  })

  it('picks the first dashboard once the list loads, until the user picks', async () => {
    const wrapper = render()
    expect(wrapper.getComponent(Select).props('modelValue' as never)).toBe('__new__')
    await flushPromises()
    expect(wrapper.getComponent(Select).props('modelValue' as never)).toBe('open')
  })

  it('adds a half-width tile and reports the dashboard', async () => {
    api.update.mockResolvedValue({ data: board('open', 3) } as never)
    const wrapper = render()
    await opened(wrapper)
    await wrapper.get('form').trigger('submit')
    await flushPromises()
    expect(api.update.mock.calls[0]?.[0].body?.tiles).toEqual([
      tile(0),
      tile(1),
      { insight_id: 'new', width: 6 },
    ])
    expect(wrapper.emitted('pinned')).toEqual([['open']])
    expect(wrapper.emitted('update:open')).toContainEqual([false])
  })

  it('discards the saved insight and shows the error when the tile write fails', async () => {
    api.update.mockRejectedValue(new Error('dashboard is full'))
    const discard = vi.fn(async () => undefined)
    const wrapper = render({ discard })
    await opened(wrapper)
    await wrapper.get('form').trigger('submit')
    await flushPromises()
    expect(discard).toHaveBeenCalledWith('new')
    expect(wrapper.emitted('pinned')).toBeUndefined()
    expect(wrapper.text()).toContain('dashboard is full')
  })

  it('saves one insight however often Add is pressed', async () => {
    let finish: (id: string) => void = () => {}
    const insight = vi.fn(() => new Promise<string>((resolve) => (finish = resolve)))
    api.update.mockResolvedValue({ data: board('open', 3) } as never)
    const wrapper = render({ insight })
    await opened(wrapper)
    await wrapper.get('form').trigger('submit')
    await wrapper.get('form').trigger('submit')
    finish('new')
    await flushPromises()
    expect(insight).toHaveBeenCalledTimes(1)
    expect(api.update).toHaveBeenCalledTimes(1)
  })
})
