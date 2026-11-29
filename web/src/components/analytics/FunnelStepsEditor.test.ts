import { PiniaColada } from '@pinia/colada'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia } from 'pinia'
import { describe, expect, it, vi } from 'vitest'

import { type FunnelSteps, MAX_STEPS } from './funnelDraft'
import FunnelStepsEditor from './FunnelStepsEditor.vue'

vi.mock('@/api/gen/sdk.gen', async (original) => ({
  ...(await original<typeof import('@/api/gen/sdk.gen')>()),
  analyticsSchemaEvents: vi.fn(async () => ({ data: { items: [], sampled: false } })),
}))

function render(value: FunnelSteps) {
  const wrapper = mount(FunnelStepsEditor, {
    props: {
      workspaceId: 'w1',
      projectId: 'p1',
      modelValue: value,
      'onUpdate:modelValue': (next: FunnelSteps) => wrapper.setProps({ modelValue: next }),
    },
    global: { plugins: [createPinia(), PiniaColada] },
  })
  return wrapper
}

function latest(wrapper: ReturnType<typeof render>): FunnelSteps {
  return wrapper.props('modelValue')
}

const two: FunnelSteps = {
  windowDays: 7,
  steps: [
    { kind: 'page', match: '/pricing' },
    { kind: 'event', match: 'signup' },
  ],
}

function button(wrapper: ReturnType<typeof render>, label: string) {
  return wrapper.get(`button[aria-label="${label}"]`)
}

function addButton(wrapper: ReturnType<typeof render>) {
  const add = wrapper.findAll('button').find((b) => b.text() === 'Add step')
  if (!add) throw new Error('no Add step button')
  return add
}

describe('FunnelStepsEditor', () => {
  it('adds an event step and leaves the old value alone', async () => {
    const wrapper = render(two)
    await flushPromises()
    await addButton(wrapper).trigger('click')
    expect(latest(wrapper).steps).toEqual([...two.steps, { kind: 'event', match: '' }])
    expect(two.steps).toHaveLength(2)
  })

  it('moves a step down and back up', async () => {
    const wrapper = render(two)
    await button(wrapper, 'Move step 1 down').trigger('click')
    expect(latest(wrapper).steps.map((s) => s.match)).toEqual(['signup', '/pricing'])
    await button(wrapper, 'Move step 2 up').trigger('click')
    expect(latest(wrapper).steps).toEqual(two.steps)
    expect(button(wrapper, 'Move step 1 up').attributes('disabled')).toBeDefined()
    expect(button(wrapper, 'Move step 2 down').attributes('disabled')).toBeDefined()
  })

  it('removes a step but keeps at least two', async () => {
    const wrapper = render({ ...two, steps: [...two.steps, { kind: 'event', match: 'paid' }] })
    await button(wrapper, 'Remove step 2').trigger('click')
    expect(latest(wrapper).steps.map((s) => s.match)).toEqual(['/pricing', 'paid'])
    expect(button(wrapper, 'Remove step 1').attributes('disabled')).toBeDefined()
  })

  it('stops adding at the step limit', () => {
    const steps = Array.from({ length: MAX_STEPS }, (_, i) => ({
      kind: 'event' as const,
      match: `e${i}`,
    }))
    const wrapper = render({ windowDays: 7, steps })
    expect(addButton(wrapper).attributes('disabled')).toBeDefined()
  })

  it('edits a path and the window', async () => {
    const wrapper = render(two)
    await wrapper.get('input[name="funnel-step-1"]').setValue('/plans')
    expect(latest(wrapper).steps[0]).toEqual({ kind: 'page', match: '/plans' })
    await wrapper.get('input[name="funnel-window"]').setValue('14')
    expect(latest(wrapper).windowDays).toBe(14)
  })
})
