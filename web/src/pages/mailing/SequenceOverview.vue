<script setup lang="ts">
import { useIntervalFn, useNow } from '@vueuse/core'
import { computed, ref } from 'vue'

import RangeToolbar from '@/components/analytics/RangeToolbar.vue'
import ErrorAlert from '@/components/ErrorAlert.vue'
import {
  engagementTiles,
  healthTiles,
  kpiTiles,
  type MessageMetric,
  messageRows,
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

const kpis = computed(() => kpiTiles(report.value, compare.value, now.value.getTime()))
const engagement = computed(() => engagementTiles(report.value, compare.value))
const health = computed(() => healthTiles(report.value, compare.value))
const metric = ref<MessageMetric>('sent')
const metricOptions: Segment<MessageMetric>[] = [
  { value: 'sent', label: 'Sent' },
  { value: 'opened', label: 'Opened' },
  { value: 'clicked', label: 'Clicked' },
]
const messages = computed(() => messageRows(report.value, metric.value))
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
      <PageSection
        title="Health"
        description="Skipped steps, and what the mail provider reported about sent mail."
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
        description="Each step's mail for the runs started in this range, ranked."
      >
        <template #actions>
          <SegmentedControl v-model="metric" :options="metricOptions" label="Rank messages by" />
        </template>
        <BarList
          :items="messages"
          :value-label="metricLabel"
          :secondary-label="metric === 'sent' ? undefined : 'Sent'"
          :loading="isPending"
          :empty="metric === 'sent' ? 'This sequence has no steps' : NOT_TRACKED"
        />
      </Card>
    </template>
  </TabPage>
</template>
