<script setup lang="ts">
import { refDebounced } from '@vueuse/core'
import { Play } from 'lucide-vue-next'
import { computed, ref, shallowRef, watch } from 'vue'

import JsonEditor from '@/components/ui/JsonEditor.vue'
import SegmentedControl from '@/components/ui/SegmentedControl.vue'
import Select, { type SelectOption } from '@/components/ui/Select.vue'
import { type DateRange, rangeLength } from '@/lib/range'
import {
  type InsightDisplay,
  type InsightQuery,
  type Interval,
  MAX_HOURLY_DAYS,
  useInsightResult,
} from '@/queries/analytics'

import IdentityNeeded from './IdentityNeeded.vue'
import {
  builderOfCode,
  codeOf,
  type EditorMode,
  type InsightEditorState,
  runOfCode,
  saveBlocker,
} from './insightCode'
import InsightControls from './InsightControls.vue'
import { hasTime, isRunnable, queryOf } from './insightDraft'
import InsightResultView from './InsightResultView.vue'
import { useInsightTrend } from './insightTrend'
import {
  type Display,
  displayOptions,
  resolveDisplay,
  storedDisplay,
  usesCurrentTraits,
} from './insightView'
import RangeToolbar from './RangeToolbar.vue'

/**
 * The insight editor shared by the new and saved insight pages: the range
 * and the Builder or Code switch, the builder or the query JSON, then the
 * result with a picker for how it draws (`display`). The builder runs once
 * typing pauses; Code runs on Run or Cmd/Ctrl+Enter, since half-typed
 * JSON would only fail. `cookieless` adds the notes a cookieless project
 * needs: funnel steps connect within one UTC day, and retention has no
 * cohorts without stored IDs.
 */
const props = defineProps<{
  workspaceId: string
  projectId: string
  today: string
  cookieless?: boolean
}>()
const range = defineModel<DateRange>('range', { required: true })
const editor = defineModel<InsightEditorState>('editor', { required: true })
const display = defineModel<InsightDisplay>('display', { default: 'auto' })

const MODES: { value: EditorMode; label: string }[] = [
  { value: 'builder', label: 'Builder' },
  { value: 'code', label: 'Code' },
]
const notice = ref('')

const draft = computed({
  get: () => editor.value.draft,
  set: (value) => (editor.value = { ...editor.value, draft: value }),
})
const code = computed({
  get: () => editor.value.code,
  set: (value) => {
    notice.value = ''
    editor.value = { ...editor.value, code: value }
  },
})

type IntervalChoice = Interval | 'auto'
const INTERVALS: SelectOption<IntervalChoice>[] = [
  { value: 'auto', label: 'Auto', description: 'By the range: hours, days, weeks or months' },
  { value: 'hour', label: 'Hourly' },
  { value: 'day', label: 'Daily' },
  { value: 'week', label: 'Weekly', description: 'Monday to Sunday, UTC' },
  { value: 'month', label: 'Monthly' },
]
const hourly = computed(() => rangeLength(range.value) <= MAX_HOURLY_DAYS)
const interval = computed({
  get: (): IntervalChoice => editor.value.draft.interval || 'auto',
  set: (value: IntervalChoice) =>
    (draft.value = { ...draft.value, interval: value === 'auto' ? '' : value }),
})
const pickedLabel = computed(() => {
  const data = result.data.value
  const picked = data && 'interval' in data ? data.interval : undefined
  return INTERVALS.find((option) => option.value === picked)?.label.toLowerCase()
})
// Auto names what the server picked, so the chart's buckets aren't a
// guess. Hourly shows only where it fits, or while the draft holds it: on
// a longer range the server draws its own pick, and the label says so.
const intervals = computed(() =>
  INTERVALS.filter(
    (option) => option.value !== 'hour' || hourly.value || interval.value === 'hour',
  ).map((option) => {
    if (option.value === 'auto' && interval.value === 'auto' && pickedLabel.value) {
      return { ...option, label: `Auto (${pickedLabel.value})` }
    }
    if (option.value === 'hour' && !hourly.value && pickedLabel.value) {
      return { ...option, label: `Hourly: up to 7 days, so ${pickedLabel.value}` }
    }
    return option
  }),
)

const TYPING_PAUSE_MS = 300
// The query and whether it can run come from the same settled draft, so
// a half-made draft never reaches the server.
const settledDraft = refDebounced(draft, TYPING_PAUSE_MS)
const ran = shallowRef<{ query: InsightQuery; code: string }>()
const shown = computed(() =>
  editor.value.mode === 'code' ? ran.value?.query : queryOf(settledDraft.value),
)
const runnable = computed(() =>
  editor.value.mode === 'code' ? ran.value !== undefined : isRunnable(settledDraft.value),
)
const result = useInsightResult(
  () => props.workspaceId,
  () => props.projectId,
  range,
  () => shown.value ?? { kind: 'people' },
  runnable,
)

const DISPLAY_LABELS: Record<Display, string> = {
  line: 'Line',
  bar: 'Bars',
  number: 'Number',
  list: 'List',
  time: 'Over time',
  funnel: 'Funnel',
  table: 'Table',
}
const displays = computed(() =>
  result.data.value
    ? displayOptions(result.data.value).map((value) => ({ value, label: DISPLAY_LABELS[value] }))
    : [],
)
const drawn = computed({
  get: (): Display =>
    result.data.value ? resolveDisplay(display.value, result.data.value) : 'line',
  set: (picked: Display) => (display.value = storedDisplay(picked)),
})
// The change shown under a number compares the query on screen, not the saved one.
const { previous } = useInsightTrend(
  () => props.workspaceId,
  () => props.projectId,
  range,
  () => shown.value ?? { kind: 'people' },
  () => runnable.value && drawn.value === 'number' && shown.value?.kind === 'events',
)

function toCode() {
  const text = codeOf(editor.value.draft)
  editor.value = { ...editor.value, mode: 'code', code: text }
  ran.value = isRunnable(editor.value.draft)
    ? { query: queryOf(editor.value.draft), code: text }
    : undefined
  notice.value = ''
}

function toBuilder() {
  const next = builderOfCode(editor.value)
  editor.value = next.editor
  notice.value = next.notice
}

const mode = computed({
  get: () => editor.value.mode,
  set: (value: EditorMode) => {
    if (value === editor.value.mode) return
    if (value === 'code') toCode()
    else toBuilder()
  },
})

function run() {
  const { query, notice: error } = runOfCode(editor.value.code)
  notice.value = error
  if (!query) return
  const same = ran.value && JSON.stringify(ran.value.query) === JSON.stringify(query)
  ran.value = { query, code: editor.value.code }
  if (same) void result.refetch()
}

// Capture runs before CodeMirror's own Mod-Enter binding (insert a line).
function onCodeKey(event: KeyboardEvent) {
  if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
    event.preventDefault()
    event.stopPropagation()
    run()
  }
}

// Funnels and retention draw one way only, so a display picked for an
// events query must not be saved with them.
watch(
  () => shown.value?.kind,
  (kind) => {
    if (kind === 'funnel' || kind === 'retention') display.value = 'auto'
  },
)

const noCohorts = computed(() => {
  const data = result.data.value
  return props.cookieless && data?.view === 'retention' && data.cohorts.length === 0
})

const stale = computed(() => editor.value.mode === 'code' && ran.value?.code !== editor.value.code)
</script>

<template>
  <RangeToolbar v-model:range="range" :today="today">
    <Select
      v-if="editor.mode === 'builder' && hasTime(draft)"
      v-model="interval"
      :options="intervals"
      label="Interval"
      size="toolbar"
    />
    <SegmentedControl v-model="mode" :options="MODES" label="Query editor" class="ml-auto" />
  </RangeToolbar>
  <p v-if="notice" role="alert" class="text-sm text-error">{{ notice }}</p>
  <InsightControls
    v-if="editor.mode === 'builder'"
    v-model="draft"
    :workspace-id="workspaceId"
    :project-id="projectId"
    :range="range"
  />
  <section
    v-else
    class="flex flex-col gap-3 rounded-box border border-base-300 bg-base-100 p-4"
    aria-label="Query JSON"
    @keydown.capture="onCodeKey"
  >
    <JsonEditor v-model="code" label="Insight query JSON" :min-lines="8" />
    <div class="flex flex-wrap items-center gap-3">
      <button type="button" class="btn gap-1.5 btn-sm" @click="run">
        <Play class="size-4" aria-hidden="true" />Run
      </button>
      <p class="text-sm text-base-content/70">
        <kbd class="kbd kbd-sm">Cmd</kbd> or <kbd class="kbd kbd-sm">Ctrl</kbd> +
        <kbd class="kbd kbd-sm">Enter</kbd> runs it.
        <template v-if="stale && ran">The result is from the last run.</template>
      </p>
    </div>
  </section>
  <section
    class="flex flex-col gap-4 rounded-box border border-base-300 bg-base-100 p-4"
    aria-label="Result"
  >
    <div class="flex flex-wrap items-center gap-2">
      <p class="text-sm font-medium">Result</p>
      <SegmentedControl
        v-if="displays.length > 1"
        v-model="drawn"
        :options="displays"
        label="Show as"
        size="sm"
        class="ml-auto"
      />
    </div>
    <p
      v-if="editor.mode === 'builder' && !isRunnable(draft)"
      class="py-6 text-center text-sm text-base-content/70"
    >
      {{ draft.kind === 'events' ? 'Pick an event to see its numbers.' : saveBlocker(editor) }}
    </p>
    <p
      v-else-if="editor.mode === 'code' && !runnable"
      class="py-6 text-center text-sm text-base-content/70"
    >
      Run the query to see its numbers.
    </p>
    <IdentityNeeded
      v-else-if="noCohorts"
      :workspace-id="workspaceId"
      :project-id="projectId"
      what="Retention"
    />
    <!-- In the builder, a draft that hasn't settled yet is a result on its way. -->
    <template v-else>
      <InsightResultView
        :result="result.data.value"
        :loading="result.isLoading.value || !runnable"
        :error="result.error.value"
        :display="display"
        :previous="previous"
        :current-traits="usesCurrentTraits(shown)"
      />
      <p
        v-if="cookieless && !result.error.value && result.data.value?.view === 'funnel'"
        class="text-sm text-base-content/70"
      >
        This project is cookieless, so a visitor's steps only connect within one UTC day.
      </p>
    </template>
  </section>
</template>
