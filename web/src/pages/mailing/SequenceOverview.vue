<script setup lang="ts">
import { useIntervalFn, useNow } from '@vueuse/core'
import { computed, ref } from 'vue'

import RangeToolbar from '@/components/analytics/RangeToolbar.vue'
import ErrorAlert from '@/components/ErrorAlert.vue'
import {
  conversionTiles,
  engagementTiles,
  healthTiles,
  kpiTiles,
  type MessageMetric,
  messageRows,
  NO_GOAL,
  NOT_TRACKED,
  OPENS_APPROXIMATE,
  reachRows,
  waitingRows,
} from '@/components/mailing/sequenceOverview'
import BarList from '@/components/ui/BarList.vue'
import Card from '@/components/ui/Card.vue'
import PageSection from '@/components/ui/PageSection.vue'
import ReportGrid from '@/components/ui/ReportGrid.vue'
import SegmentedControl, { type Segment } from '@/components/ui/SegmentedControl.vue'
import StatTiles from '@/components/ui/StatTiles.vue'
import TabPage from '@/components/ui/TabPage.vue'
import { useReportRange } from '@/composables/useReportRange'
import { formatNumber } from '@/lib/format'
import { useGoals } from '@/queries/analytics'
import { useSequence, useSequenceReport } from '@/queries/mailing'

const props = defineProps<{ workspaceId: string; projectId: string; sequenceId: string }>()
const { data: sequence } = useSequence(
  () => props.workspaceId,
  () => props.sequenceId,
)
const { today, range, compare } = useReportRange()
const {
  data: report,
  isPending,
  error,
} = useSequenceReport(
  () => props.workspaceId,
  () => props.sequenceId,
  range,
  compare,
)
// The open day moves on without a reload.
const now = useNow({ scheduler: (tick) => useIntervalFn(tick, 60_000) })

const { data: goals } = useGoals(
  () => props.workspaceId,
  () => props.projectId,
)
const hasGoal = computed(() => Boolean(sequence.value?.goal_id))
const conversionDescription = computed(() => {
  const current = sequence.value
  if (!current?.goal_id) return NO_GOAL
  const goal = goals.value?.items.find((item) => item.id === current.goal_id)
  const days = current.goal_window_days
  return `Of the runs started in this range, those whose contact reached ${goal ? `the ${goal.name} goal` : 'the goal'} within ${formatNumber(days)} ${days === 1 ? 'day' : 'days'}. Only analytics people identified with an email count.`
})
const convertedPeople = computed(
  () =>
    `/w/${props.workspaceId}/p/${props.projectId}/mailing/sequences/${props.sequenceId}?enrollments=converted`,
)

const kpis = computed(() =>
  kpiTiles(report.value, compare.value, now.value.getTime(), hasGoal.value),
)
const conversion = computed(() => conversionTiles(report.value, compare.value, hasGoal.value))
const engagement = computed(() => engagementTiles(report.value, compare.value))
const health = computed(() => healthTiles(report.value, compare.value, now.value.getTime()))
const metric = ref<MessageMetric>('sent')
const metricOptions: Segment<MessageMetric>[] = [
  { value: 'sent', label: 'Sent' },
  { value: 'opened', label: 'Opened' },
  { value: 'clicked', label: 'Clicked' },
  { value: 'converted', label: 'Converted' },
]
const messages = computed(() => messageRows(report.value, metric.value, hasGoal.value))
const messagesEmpty = computed(() => {
  if (metric.value === 'sent') return 'This sequence has no steps'
  if (metric.value === 'converted')
    return hasGoal.value ? 'No run converted in this range' : NO_GOAL
  return NOT_TRACKED
})
const metricLabel = computed(
  () => metricOptions.find((option) => option.value === metric.value)?.label ?? '',
)
const reach = computed(() => reachRows(report.value))
const waiting = computed(() => waitingRows(report.value))
const started = computed(() => report.value?.totals.started ?? 0)
const waitingTotal = computed(() => waiting.value.reduce((sum, row) => sum + row.value, 0))
</script>

<template>
  <TabPage
    :title="sequence?.name ?? ''"
    description="Runs and step mails by UTC day. Erasing an address takes it out of these counts."
  >
    <RangeToolbar v-model:range="range" v-model:compare="compare" :today="today" with-compare />
    <ErrorAlert v-if="error" :error="error" />
    <template v-else>
      <StatTiles :tiles="kpis" :loading="isPending" />
      <PageSection title="Engagement" :description="OPENS_APPROXIMATE">
        <StatTiles :tiles="engagement" :loading="isPending" />
      </PageSection>
      <PageSection title="Conversion" :description="conversionDescription">
        <template #actions>
          <RouterLink v-if="hasGoal" class="link text-sm" :to="convertedPeople"
            >View converted people</RouterLink
          >
        </template>
        <StatTiles :tiles="conversion" :loading="isPending" />
      </PageSection>
      <PageSection
        title="Health"
        description="Failed and skipped steps, and what the mail provider reported about sent mail."
      >
        <StatTiles :tiles="health" :loading="isPending" />
      </PageSection>
      <ReportGrid>
        <Card
          title="Step reach"
          :description="`How far the ${formatNumber(started)} runs started in this range got. A step counts once its mail was sent, failed or skipped.`"
        >
          <BarList
            :items="reach"
            :max="started"
            value-label="Reached"
            secondary-label="Sent"
            :loading="isPending"
            empty="This sequence has no steps"
          />
        </Card>
        <Card
          title="In the sequence now"
          :description="`${formatNumber(waitingTotal)} runs waiting for their next step, whatever the range.`"
        >
          <BarList
            :items="waiting"
            :max="waitingTotal"
            value-label="Waiting"
            :loading="isPending"
            empty="Nobody is waiting for a step"
          />
        </Card>
      </ReportGrid>
      <Card
        title="Messages"
        description="Each step's mail for the runs started in this range, ranked. Converted credits the last step mail a run got before it reached the goal."
      >
        <template #actions>
          <SegmentedControl v-model="metric" :options="metricOptions" label="Rank messages by" />
        </template>
        <BarList
          :items="messages"
          :value-label="metricLabel"
          :secondary-label="metric === 'sent' ? undefined : 'Sent'"
          :loading="isPending"
          :empty="messagesEmpty"
        />
      </Card>
    </template>
  </TabPage>
</template>
