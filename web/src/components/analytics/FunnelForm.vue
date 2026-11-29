<script setup lang="ts">
import { computed } from 'vue'

import Field from '@/components/ui/Field.vue'

import type { FunnelDraft, FunnelSteps } from './funnelDraft'
import FunnelStepsEditor from './FunnelStepsEditor.vue'

/** The fields of the funnel create and edit panels. */
defineProps<{ workspaceId: string; projectId: string }>()
const draft = defineModel<FunnelDraft>({ required: true })

const steps = computed({
  get: (): FunnelSteps => ({ windowDays: draft.value.windowDays, steps: draft.value.steps }),
  set: (value: FunnelSteps) => {
    draft.value = { ...draft.value, ...value }
  },
})
</script>

<template>
  <Field label="Name">
    <input
      v-model="draft.name"
      name="funnel-name"
      required
      maxlength="100"
      class="input w-full"
      placeholder="Signup"
    />
  </Field>
  <FunnelStepsEditor v-model="steps" :workspace-id="workspaceId" :project-id="projectId" />
</template>
