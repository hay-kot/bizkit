<script setup lang="ts">
import { Plus } from 'lucide-vue-next'
import { computed, ref } from 'vue'

import Combobox, { type ComboOption } from '@/components/ui/Combobox.vue'
import Popover from '@/components/ui/Popover.vue'
import type { DayRange } from '@/lib/range'
import { useSchemaKeys, useSchemaValues } from '@/queries/analytics'

import { propertyFilter } from './eventColumns'

/**
 * The explorer's "Add filter" popover: an event property from the schema
 * lookups (or typed) and one of its top values (or typed), added as the
 * explorer's `key=value` equality filter.
 */
const props = defineProps<{
  workspaceId: string
  projectId: string
  range: DayRange
  /** The picked event name, so keys and values come from that event only. */
  event: string | null
  disabled?: boolean
}>()
const emit = defineEmits<{ add: [filter: string] }>()

const key = ref('')
const value = ref('')
const tried = ref(false)

const scope = computed(() => ({
  event: props.event ?? undefined,
  from: props.range.from,
  to: props.range.to,
}))
const keys = useSchemaKeys(
  () => props.workspaceId,
  () => props.projectId,
  () => ({ source: 'property' as const, limit: 100, ...scope.value }),
)
const values = useSchemaValues(
  () => props.workspaceId,
  () => props.projectId,
  () => ({ source: 'property' as const, key: key.value.trim(), ...scope.value }),
)

const keyOptions = computed((): ComboOption[] =>
  (keys.data.value?.items ?? []).map((k) => ({ value: k.key, count: k.count })),
)
const valueOptions = computed((): ComboOption[] =>
  (values.data.value?.items ?? []).map((v) => ({ value: v.value, count: v.count })),
)
const filter = computed(() => propertyFilter(key.value, value.value))
const problem = computed(() => {
  const trimmed = key.value.trim()
  if (trimmed === '') return 'Pick a property.'
  if (trimmed.includes('=')) return 'A property name can’t hold “=”.'
  return 'Pick or type a value.'
})

function reset() {
  key.value = ''
  value.value = ''
  tried.value = false
}

// Add stays enabled: a value typed but not yet committed lands on blur,
// which runs on the button's mousedown, before its click.
function add(close: () => void) {
  tried.value = true
  if (filter.value === null) return
  emit('add', filter.value)
  reset()
  close()
}
</script>

<template>
  <Popover label="Add filter" @close="reset">
    <template #trigger="{ toggle, controls, open }">
      <button
        type="button"
        class="btn h-9 gap-1.5"
        aria-haspopup="dialog"
        :aria-expanded="open"
        :aria-controls="controls"
        :disabled="disabled"
        @click="toggle"
      >
        <Plus class="size-4" aria-hidden="true" />Add filter
      </button>
    </template>
    <template #default="{ close }">
      <form class="flex w-64 flex-col gap-3" @submit.prevent="add(close)">
        <Combobox
          v-model="key"
          :options="keyOptions"
          label="Property"
          placeholder="Pick a property"
          allow-custom
          size="sm"
          name="event-filter-key"
        />
        <Combobox
          v-model="value"
          :options="valueOptions"
          label="Value"
          placeholder="Pick or type a value"
          allow-custom
          size="sm"
          name="event-filter-value"
        />
        <p v-if="tried && filter === null" role="alert" class="text-xs text-error">
          {{ problem }}
        </p>
        <div class="flex justify-end gap-2">
          <button type="button" class="btn btn-ghost btn-sm" @click="close()">Cancel</button>
          <button type="submit" class="btn btn-primary btn-sm">Add filter</button>
        </div>
      </form>
    </template>
  </Popover>
</template>
