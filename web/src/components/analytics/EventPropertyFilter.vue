<script setup lang="ts">
import { Plus } from 'lucide-vue-next'

import Popover from '@/components/ui/Popover.vue'
import type { DayRange } from '@/lib/range'

import EventPropertyFilterForm from './EventPropertyFilterForm.vue'

/**
 * The explorer's "Add filter" popover: an event property from the schema
 * lookups (or typed) and one of its top values (or typed), added as the
 * explorer's `key=value` equality filter.
 */
defineProps<{
  workspaceId: string
  projectId: string
  range: DayRange
  /** The picked event name, so keys and values come from that event only. */
  event: string | null
  disabled?: boolean
}>()
const emit = defineEmits<{ add: [filter: string] }>()

function add(filter: string, close: () => void) {
  emit('add', filter)
  close()
}
</script>

<template>
  <Popover label="Add filter">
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
      <EventPropertyFilterForm
        :workspace-id="workspaceId"
        :project-id="projectId"
        :range="range"
        :event="event"
        @add="(filter: string) => add(filter, close)"
        @cancel="close()"
      />
    </template>
  </Popover>
</template>
