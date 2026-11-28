<script setup lang="ts">
import { ExternalLink, Eye, Filter, User, Zap } from 'lucide-vue-next'

import CodeBlock from '@/components/ui/CodeBlock.vue'
import CopyButton from '@/components/ui/CopyButton.vue'
import DataTable, { type Column } from '@/components/ui/DataTable.vue'
import DescriptionList from '@/components/ui/DescriptionList.vue'
import { formatDateTime, formatRelative } from '@/lib/format'
import type { EventItem } from '@/queries/analytics'

import { eventUrl, personLabel } from './eventColumns'

/**
 * The explorer's activity table: one dense row per event with the columns
 * the viewer picked, and a row that expands to every stored field, the
 * props and the event's actions.
 */
const props = defineProps<{
  workspaceId: string
  projectId: string
  events: EventItem[]
  columns: Column[]
  loading: boolean
  error: unknown
}>()
const emit = defineEmits<{ filterEvent: [name: string] }>()

const SOURCE: Record<string, string> = { web: 'Browser', server: 'Server' }

function personPath(personId: string) {
  return `/w/${props.workspaceId}/p/${props.projectId}/analytics/people/${personId}`
}

function facts(event: EventItem) {
  return [
    { key: 'time', label: 'Time', value: formatDateTime(event.ts) },
    { key: 'person', label: 'Person', value: personLabel(event) },
    { key: 'user', label: 'User ID', value: event.user_id ?? '—' },
    { key: 'url', label: 'URL', value: eventUrl(event) ?? event.path ?? '—' },
    { key: 'referrer', label: 'Referrer', value: event.referrer_host ?? '—' },
    { key: 'source', label: 'Source', value: SOURCE[event.source] ?? event.source },
    { key: 'browser', label: 'Browser', value: event.browser ?? '—' },
    { key: 'os', label: 'OS', value: event.os ?? '—' },
    { key: 'device', label: 'Device', value: event.device ?? '—' },
    { key: 'country', label: 'Country', value: event.country ?? '—' },
  ]
}
</script>

<template>
  <DataTable
    :columns="columns"
    :rows="events"
    :row-key="(e) => String(e.id)"
    :loading="loading"
    :error="error"
    :empty="{ title: 'No events in this range' }"
    label="Recent events"
  >
    <template #cell-event="{ row }">
      <span class="flex items-center gap-2">
        <component
          :is="row.name === 'pageview' ? Eye : Zap"
          class="size-4 shrink-0 text-base-content/60"
          aria-hidden="true"
        />
        <span class="font-medium">{{ row.name }}</span>
      </span>
    </template>
    <template #cell-person="{ row }">
      <span class="flex items-center gap-2 text-sm">
        <span
          class="flex size-6 shrink-0 items-center justify-center rounded-full bg-base-200 text-xs font-medium uppercase"
          aria-hidden="true"
        >
          <template v-if="row.person_id">{{ personLabel(row).slice(0, 1) }}</template>
          <User v-else class="size-3.5" />
        </span>
        <RouterLink
          v-if="row.person_id"
          :to="personPath(row.person_id)"
          class="block w-40 link truncate"
          >{{ personLabel(row) }}</RouterLink
        >
        <span v-else class="text-base-content/70">Anonymous</span>
      </span>
    </template>
    <template #cell-url="{ row }">
      <span class="flex items-center gap-1.5 text-sm">
        <span class="block w-56 truncate">{{ row.path ?? '' }}</span>
        <a
          v-if="eventUrl(row)"
          :href="eventUrl(row) ?? undefined"
          target="_blank"
          rel="noopener noreferrer"
          class="text-base-content/60 hover:text-base-content"
          :aria-label="`Open ${eventUrl(row)}`"
          ><ExternalLink class="size-3.5" aria-hidden="true"
        /></a>
      </span>
    </template>
    <template #cell-source="{ row }"
      ><span class="text-sm">{{ SOURCE[row.source] ?? row.source }}</span></template
    >
    <template #cell-referrer="{ row }"
      ><span class="text-sm">{{ row.referrer_host ?? '—' }}</span></template
    >
    <template #cell-browser="{ row }"
      ><span class="text-sm">{{ row.browser ?? '—' }}</span></template
    >
    <template #cell-os="{ row }"
      ><span class="text-sm">{{ row.os ?? '—' }}</span></template
    >
    <template #cell-device="{ row }"
      ><span class="text-sm capitalize">{{ row.device ?? '—' }}</span></template
    >
    <template #cell-country="{ row }"
      ><span class="text-sm">{{ row.country ?? '—' }}</span></template
    >
    <template #cell-time="{ row }">
      <time
        :datetime="row.ts"
        :title="formatDateTime(row.ts)"
        class="text-sm whitespace-nowrap text-base-content/70"
        >{{ formatRelative(row.ts) }}</time
      >
    </template>
    <template #expanded="{ row }">
      <div class="flex flex-col gap-4 py-2">
        <DescriptionList :items="facts(row)" />
        <CodeBlock :code="JSON.stringify(row.props, null, 2)" language="json" size="sm" />
        <div class="flex flex-wrap gap-2">
          <button type="button" class="btn gap-1.5 btn-sm" @click="emit('filterEvent', row.name)">
            <Filter class="size-4" aria-hidden="true" />Filter to {{ row.name }}
          </button>
          <RouterLink
            v-if="row.person_id"
            :to="personPath(row.person_id)"
            class="btn gap-1.5 btn-sm"
          >
            <User class="size-4" aria-hidden="true" />Open person
          </RouterLink>
          <CopyButton :text="JSON.stringify(row.props)" label="Copy properties" />
        </div>
      </div>
    </template>
  </DataTable>
</template>
