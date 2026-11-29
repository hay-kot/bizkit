<script setup lang="ts">
import { LayoutDashboard, Pencil, Trash2 } from 'lucide-vue-next'
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import AddToDashboardPanel from '@/components/analytics/AddToDashboardPanel.vue'
import AnalyticsShell from '@/components/analytics/AnalyticsShell.vue'
import {
  canonicalQuery,
  currentQuery,
  editorOfDraft,
  editorOfQuery,
  type InsightEditorState,
  saveBlocker,
} from '@/components/analytics/insightCode'
import InsightEditor from '@/components/analytics/InsightEditor.vue'
import ErrorAlert from '@/components/ErrorAlert.vue'
import DetailActions from '@/components/ui/DetailActions.vue'
import Field from '@/components/ui/Field.vue'
import FormPanel from '@/components/ui/FormPanel.vue'
import MenuItem from '@/components/ui/MenuItem.vue'
import { useReportRange } from '@/composables/useReportRange'
import { runAction } from '@/lib/action'
import { type DateRange, presetRange, savedPreset } from '@/lib/range'
import {
  type InsightDisplay,
  type InsightRange,
  useDeleteInsight,
  useInsight,
  useUpdateInsight,
} from '@/queries/analytics'

const props = defineProps<{
  workspaceId: string
  projectId: string
  projectName: string
  insightId: string
}>()
const route = useRoute()
const router = useRouter()
const { today, range: urlRange } = useReportRange()
const { data: insight, error: insightError } = useInsight(
  () => props.workspaceId,
  () => props.insightId,
)
const base = computed(() => `/w/${props.workspaceId}/p/${props.projectId}/analytics`)

// The URL's project comes from the link, the insight's from the server.
watch(insight, (loaded) => {
  if (loaded && loaded.project_id !== props.projectId) {
    void router.replace(
      `/w/${props.workspaceId}/p/${loaded.project_id}/analytics/insights/${loaded.id}`,
    )
  }
})

/** The URL's range when it names one, else the insight's own. */
const range = computed<DateRange>({
  get: () => {
    const saved = insight.value?.range
    if (route.query.range || !saved) return urlRange.value
    return { preset: saved, ...presetRange(saved, today.value) }
  },
  set: (next) => (urlRange.value = next),
})

const editor = ref<InsightEditorState>(editorOfDraft())
const display = ref<InsightDisplay>('auto')
// Seed the editor once per insight: refetches after a rename or a pin must
// not throw away edits that aren't saved yet.
watch(
  () => insight.value?.id,
  (id) => {
    if (!id || !insight.value) return
    editor.value = editorOfQuery(insight.value.query)
    display.value = insight.value.display
  },
  { immediate: true },
)
const savedRange = computed((): InsightRange => {
  return savedPreset(range.value.preset) ?? insight.value?.range ?? '30d'
})
const dirty = computed(() => {
  const saved = insight.value
  if (!saved) return false
  const query = currentQuery(editor.value)
  return (
    !query.ok ||
    canonicalQuery(query.value) !== canonicalQuery(saved.query) ||
    savedRange.value !== saved.range ||
    display.value !== saved.display
  )
})

const update = useUpdateInsight()
function onSave() {
  const query = currentQuery(editor.value)
  if (!query.ok) return
  return runAction({
    run: () =>
      update.mutateAsync({
        path: { workspace_id: props.workspaceId, insight_id: props.insightId },
        body: { query: query.value, range: savedRange.value, display: display.value },
      }),
    success: 'Insight saved',
  })
}

const renaming = ref(false)
const name = ref('')
function openRename() {
  name.value = insight.value?.name ?? ''
  update.reset()
  renaming.value = true
}
async function onRename() {
  await update.mutateAsync({
    path: { workspace_id: props.workspaceId, insight_id: props.insightId },
    body: { name: name.value },
  })
  renaming.value = false
}

const pinning = ref(false)
function openPin() {
  pinning.value = true
}
async function onPinned(boardId: string) {
  await router.push(`${base.value}/dashboards/${boardId}`)
}

const remove = useDeleteInsight()
function onDelete() {
  const saved = insight.value
  const label = saved?.name ?? 'this insight'
  const boards = saved?.dashboards.map((d) => d.name) ?? []
  return runAction({
    confirm: {
      title: `Delete ${label}?`,
      message: boards.length
        ? `It also leaves ${boards.length === 1 ? 'the dashboard' : 'the dashboards'} ${boards.join(', ')}.`
        : 'This removes the saved insight. Events stay.',
      confirmLabel: 'Delete insight',
    },
    run: async () => {
      await remove.mutateAsync({
        path: { workspace_id: props.workspaceId, insight_id: props.insightId },
      })
      return true
    },
    success: `Deleted ${label}`,
  }).then(async (deleted) => {
    if (deleted) await router.push(`${base.value}/insights`)
  })
}
</script>

<template>
  <AnalyticsShell
    :workspace-id="workspaceId"
    :project-id="projectId"
    :project-name="projectName"
    gate="events"
    :title="insight?.name ?? 'Insight'"
    :description="
      insight?.dashboards.length
        ? `On ${insight.dashboards.map((d) => d.name).join(', ')}.`
        : 'A saved insight. Change it and save, or add it to a dashboard.'
    "
  >
    <template #actions>
      <DetailActions
        :actions="[
          { label: 'Add to dashboard', icon: LayoutDashboard, run: openPin, disabled: !insight },
        ]"
        :save="{
          form: 'insight-form',
          dirty,
          pending: update.isLoading.value && !renaming,
          blocked: saveBlocker(editor),
        }"
      >
        <template #menu>
          <MenuItem @select="openRename"
            ><Pencil class="size-4" aria-hidden="true" />Rename</MenuItem
          >
          <MenuItem danger @select="onDelete">
            <Trash2 class="size-4" aria-hidden="true" />Delete insight
          </MenuItem>
        </template>
      </DetailActions>
    </template>
    <template #default="{ site }">
      <ErrorAlert v-if="insightError" :error="insightError" />
      <p v-if="!savedPreset(range.preset)" class="text-sm text-base-content/70">
        This range isn't saved. The insight opens on its saved range.
      </p>
      <!-- Save submits this form from the header. The editor stays outside it,
           so Enter in a builder field never saves. -->
      <form id="insight-form" class="hidden" @submit.prevent="onSave" />
      <InsightEditor
        v-if="insight"
        v-model:range="range"
        v-model:editor="editor"
        v-model:display="display"
        :workspace-id="workspaceId"
        :project-id="projectId"
        :today="today"
        :cookieless="site.identity_mode === 'cookieless'"
      />

      <FormPanel
        :open="renaming"
        variant="dialog"
        title="Rename insight"
        submit-label="Rename"
        :pending="update.isLoading.value"
        :error="update.error.value"
        @close="renaming = false"
        @submit="onRename"
      >
        <Field label="Name">
          <input v-model="name" name="insight-name" class="input w-full" required maxlength="100" />
        </Field>
      </FormPanel>

      <AddToDashboardPanel
        v-model:open="pinning"
        :workspace-id="workspaceId"
        :project-id="projectId"
        :hide="insight?.dashboards.map((d) => d.id) ?? []"
        :insight="async () => insightId"
        @pinned="onPinned"
      />
    </template>
  </AnalyticsShell>
</template>
