<script setup lang="ts">
import { useIntervalFn, useNow } from '@vueuse/core'
import { computed } from 'vue'

import RangeToolbar from '@/components/analytics/RangeToolbar.vue'
import ErrorAlert from '@/components/ErrorAlert.vue'
import {
  healthTiles,
  kpiTiles,
  reachRows,
  waitingRows,
} from '@/components/mailing/sequenceOverview'
import BarList from '@/components/ui/BarList.vue'
import Card from '@/components/ui/Card.vue'
import PageSection from '@/components/ui/PageSection.vue'
import ReportGrid from '@/components/ui/ReportGrid.vue'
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
const health = computed(() => healthTiles(report.value, compare.value))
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
    </template>
  </TabPage>
</template>
