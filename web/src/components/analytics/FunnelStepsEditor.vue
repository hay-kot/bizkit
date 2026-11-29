<script setup lang="ts">
import { ArrowDown, ArrowUp, Plus, Trash2 } from 'lucide-vue-next'

import { computed } from 'vue'

import Combobox from '@/components/ui/Combobox.vue'
import Field from '@/components/ui/Field.vue'
import Select from '@/components/ui/Select.vue'
import { eventOptions, useSchemaEvents } from '@/queries/analytics'

import { type FunnelSteps, MAX_STEPS, MIN_STEPS } from './funnelDraft'

/**
 * A funnel's window and ordered steps, shared by the funnel panels and
 * the insight Builder.
 */
const props = defineProps<{ workspaceId: string; projectId: string }>()
const draft = defineModel<FunnelSteps>({ required: true })

// Page steps match paths, so the event list leaves page views out. Free text
// stays allowed: a funnel can name an event the site doesn't send yet.
const schemaEvents = useSchemaEvents(
  () => props.workspaceId,
  () => props.projectId,
  { limit: 200 },
)
const customEvents = computed(() =>
  eventOptions(schemaEvents.data.value?.items ?? []).filter((o) => o.value !== 'pageview'),
)

const kinds = [
  { value: 'page' as const, label: 'Page' },
  { value: 'event' as const, label: 'Event' },
]

function move(index: number, by: number) {
  const steps = [...draft.value.steps]
  const [step] = steps.splice(index, 1)
  if (!step) return
  steps.splice(index + by, 0, step)
  draft.value = { ...draft.value, steps }
}

const windowDays = computed({
  get: () => draft.value.windowDays,
  set: (value: number) => {
    draft.value = { ...draft.value, windowDays: value }
  },
})

function setStep(index: number, patch: Partial<FunnelSteps['steps'][number]>) {
  draft.value = {
    ...draft.value,
    steps: draft.value.steps.map((step, i) => (i === index ? { ...step, ...patch } : step)),
  }
}

function remove(index: number) {
  draft.value = { ...draft.value, steps: draft.value.steps.filter((_, i) => i !== index) }
}

function add() {
  draft.value = { ...draft.value, steps: [...draft.value.steps, { kind: 'event', match: '' }] }
}
</script>

<template>
  <Field label="Window" hint="Days after the first step in which the rest must happen.">
    <input
      v-model.number="windowDays"
      name="funnel-window"
      type="number"
      min="1"
      max="90"
      required
      class="input w-32"
    />
  </Field>
  <fieldset class="flex flex-col gap-2">
    <legend class="mb-2 text-sm font-medium">Steps</legend>
    <p class="text-sm text-base-content/70">
      A page path (exact, or a prefix ending in *) or an event name, in order.
    </p>
    <ol class="flex flex-col gap-2">
      <li v-for="(step, i) in draft.steps" :key="i" class="flex items-center gap-2">
        <span class="w-5 text-sm text-base-content/70 tabular-nums">{{ i + 1 }}</span>
        <Select
          :model-value="step.kind"
          :options="kinds"
          :label="`Step ${i + 1} kind`"
          size="sm"
          @update:model-value="setStep(i, { kind: $event })"
        />
        <Combobox
          v-if="step.kind === 'event'"
          :model-value="step.match"
          :options="customEvents"
          allow-custom
          required
          :name="`funnel-step-${i + 1}`"
          placeholder="signup_completed"
          :label="`Step ${i + 1} event name`"
          size="sm"
          class="flex-1"
          @update:model-value="setStep(i, { match: $event })"
        />
        <input
          v-else
          :value="step.match"
          :name="`funnel-step-${i + 1}`"
          required
          class="input flex-1 input-sm"
          placeholder="/pricing"
          :aria-label="`Step ${i + 1} path`"
          @input="setStep(i, { match: ($event.target as HTMLInputElement).value })"
        />
        <button
          type="button"
          class="btn btn-square btn-ghost btn-xs"
          :disabled="i === 0"
          :aria-label="`Move step ${i + 1} up`"
          @click="move(i, -1)"
        >
          <ArrowUp class="size-4" aria-hidden="true" />
        </button>
        <button
          type="button"
          class="btn btn-square btn-ghost btn-xs"
          :disabled="i === draft.steps.length - 1"
          :aria-label="`Move step ${i + 1} down`"
          @click="move(i, 1)"
        >
          <ArrowDown class="size-4" aria-hidden="true" />
        </button>
        <button
          type="button"
          class="btn btn-square btn-ghost btn-xs"
          :disabled="draft.steps.length <= MIN_STEPS"
          :aria-label="`Remove step ${i + 1}`"
          @click="remove(i)"
        >
          <Trash2 class="size-4" aria-hidden="true" />
        </button>
      </li>
    </ol>
    <button
      type="button"
      class="btn self-start btn-ghost btn-sm"
      :disabled="draft.steps.length >= MAX_STEPS"
      @click="add"
    >
      <Plus class="size-4" aria-hidden="true" />Add step
    </button>
  </fieldset>
</template>
