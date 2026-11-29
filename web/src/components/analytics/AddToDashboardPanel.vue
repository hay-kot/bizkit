<script setup lang="ts">
import { computed, ref, watch } from 'vue'

import Field from '@/components/ui/Field.vue'
import FormPanel from '@/components/ui/FormPanel.vue'
import Select from '@/components/ui/Select.vue'
import { useCreateDashboard, useDashboards, useUpdateDashboard } from '@/queries/analytics'

import { MAX_TILES } from './dashboardEdit'

/**
 * The Add to dashboard dialog: pick a dashboard of the project, or name a
 * new one, and the insight joins it as a half-width tile. `insight` gives
 * the insight to add, and may save one first (the Funnel page saves a
 * funnel insight). When the tile write then fails, `discard` gets that ID,
 * so a page that saved an insight only for this can delete it again.
 * Dashboards in `hide` (those that already hold the insight) and full
 * ones are left out. Emits `pinned` with the dashboard's ID.
 */
const props = defineProps<{
  workspaceId: string
  projectId: string
  hide: string[]
  insight: () => Promise<string>
  discard?: (insightId: string) => Promise<void>
}>()
const open = defineModel<boolean>('open', { required: true })
const emit = defineEmits<{ pinned: [dashboardId: string] }>()

const NEW_DASHBOARD = '__new__'
const dashboards = useDashboards(
  () => props.workspaceId,
  () => props.projectId,
)
const options = computed(() => [
  ...(dashboards.data.value?.items ?? [])
    .filter((board) => !props.hide.includes(board.id) && board.tiles.length < MAX_TILES)
    .map((board) => ({ value: board.id, label: board.name })),
  { value: NEW_DASHBOARD, label: 'New dashboard' },
])
const target = ref(NEW_DASHBOARD)
// Until the user picks, the choice follows the list, so a dialog opened
// before the dashboards load still lands on the first one.
const picked = ref(false)
const choice = computed({
  get: () => target.value,
  set: (value: string) => {
    picked.value = true
    target.value = value
  },
})
const name = ref('')
const pending = ref(false)
const error = ref<unknown>()
const createDashboard = useCreateDashboard()
const updateDashboard = useUpdateDashboard()

watch(open, (opened) => {
  if (!opened) return
  picked.value = false
  target.value = options.value[0]?.value ?? NEW_DASHBOARD
  name.value = ''
  error.value = undefined
})
watch(options, (next) => {
  if (open.value && !picked.value) target.value = next[0]?.value ?? NEW_DASHBOARD
})

async function addTile(insightId: string): Promise<string> {
  const path = { workspace_id: props.workspaceId }
  const tile = { insight_id: insightId, width: 6 as const }
  if (target.value === NEW_DASHBOARD) {
    const board = await createDashboard.mutateAsync({
      path,
      body: { project_id: props.projectId, name: name.value, tiles: [tile] },
    })
    return board.id
  }
  const board = dashboards.data.value?.items.find((b) => b.id === target.value)
  await updateDashboard.mutateAsync({
    path: { ...path, dashboard_id: target.value },
    body: { tiles: [...(board?.tiles ?? []), tile] },
  })
  return target.value
}

async function onSubmit() {
  if (pending.value) return
  pending.value = true
  error.value = undefined
  try {
    const insightId = await props.insight()
    try {
      const boardId = await addTile(insightId)
      open.value = false
      emit('pinned', boardId)
    } catch (failed) {
      // Best effort: the tile error is the one worth showing.
      await props.discard?.(insightId).catch(() => undefined)
      throw failed
    }
  } catch (failed) {
    error.value = failed
  } finally {
    pending.value = false
  }
}
</script>

<template>
  <FormPanel
    :open="open"
    variant="dialog"
    title="Add to dashboard"
    submit-label="Add to dashboard"
    :pending="pending"
    :error="error"
    @close="open = false"
    @submit="onSubmit"
  >
    <Field label="Dashboard">
      <Select v-model="choice" :options="options" label="Dashboard" name="dashboard" />
    </Field>
    <Field v-if="target === NEW_DASHBOARD" label="New dashboard name">
      <input v-model="name" name="dashboard-name" class="input w-full" required maxlength="100" />
    </Field>
  </FormPanel>
</template>
