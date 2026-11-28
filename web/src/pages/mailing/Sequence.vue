<script setup lang="ts">
import {
  ArrowDown,
  ArrowUp,
  Clock,
  Inbox,
  LogOut,
  Plus,
  Trash2,
  UserPlus,
  Users,
} from 'lucide-vue-next'
import { refDebounced } from '@vueuse/core'
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import EntitySections from '@/components/EntitySections.vue'
import ErrorAlert from '@/components/ErrorAlert.vue'
import StatusBadge from '@/components/mailing/StatusBadge.vue'
import Card from '@/components/ui/Card.vue'
import Checkbox from '@/components/ui/Checkbox.vue'
import DataTable from '@/components/ui/DataTable.vue'
import DescriptionList from '@/components/ui/DescriptionList.vue'
import DetailActions from '@/components/ui/DetailActions.vue'
import Field from '@/components/ui/Field.vue'
import FormPanel from '@/components/ui/FormPanel.vue'
import MenuItem from '@/components/ui/MenuItem.vue'
import PageSection from '@/components/ui/PageSection.vue'
import Select from '@/components/ui/Select.vue'
import TabPage from '@/components/ui/TabPage.vue'
import Timeline from '@/components/ui/Timeline.vue'
import TimelineItem from '@/components/ui/TimelineItem.vue'
import { runAction } from '@/lib/action'
import { formatDate, formatDateTime, formatNumber } from '@/lib/format'
import { useGoals } from '@/queries/analytics'
import {
  type Enrollment,
  ROWS_SHOWN,
  type Sequence,
  type SequenceTrigger,
  useContacts,
  useDeleteSequence,
  useEnroll,
  useEnrollments,
  useExitEnrollment,
  useMailingList,
  useSequence,
  useSequenceDeliveries,
  useUpdateSequence,
} from '@/queries/mailing'

const props = defineProps<{
  workspaceId: string
  projectId: string
  sequenceId: string
}>()
const router = useRouter()
const route = useRoute()
const { data: sequence, error: sequenceError } = useSequence(
  () => props.workspaceId,
  () => props.sequenceId,
)
const { data: list } = useMailingList(
  () => props.workspaceId,
  () => sequence.value?.list_id ?? null,
)
type EnrollmentFilter = 'all' | 'converted'
const enrollmentFilter = computed<EnrollmentFilter>({
  get: () => (route.query.enrollments === 'converted' ? 'converted' : 'all'),
  set: (value) => {
    const query = { ...route.query, enrollments: value === 'converted' ? value : undefined }
    void router.replace({ query })
  },
})
const enrollmentFilterOptions: { value: EnrollmentFilter; label: string }[] = [
  { value: 'all', label: 'All runs' },
  { value: 'converted', label: 'Converted' },
]

const {
  data: enrollments,
  isPending: enrollmentsPending,
  error: enrollmentsError,
} = useEnrollments(
  () => props.workspaceId,
  () => props.sequenceId,
  () => enrollmentFilter.value === 'converted',
)
const {
  data: deliveries,
  isPending: deliveriesPending,
  error: deliveriesError,
} = useSequenceDeliveries(
  () => props.workspaceId,
  () => props.sequenceId,
)

/** A step as the editor holds it; `key` stays put while steps move. */
interface DraftStep {
  key: string
  id?: string
  // A string only while the input is empty.
  delay_hours: number | string
  subject: string
  body_md: string
}

const name = ref('')
const trigger = ref<SequenceTrigger>('on_join')
const enabled = ref(false)
const tracking = ref(false)
// '' is no goal.
const goalId = ref('')
// A string only while the input is empty.
const windowDays = ref<number | string>(30)
const steps = ref<DraftStep[]>([])
let nextKey = 0

function draftSteps(loaded: Sequence): DraftStep[] {
  return loaded.steps.map((step) => ({
    key: step.id,
    id: step.id,
    delay_hours: step.delay_hours,
    subject: step.subject,
    body_md: step.body_md,
  }))
}

function sameSteps(a: DraftStep[], b: DraftStep[]): boolean {
  return (
    a.length === b.length &&
    a.every(
      (step, i) =>
        step.id === b[i]?.id &&
        step.delay_hours === b[i]?.delay_hours &&
        step.subject.trim() === b[i]?.subject.trim() &&
        step.body_md === b[i]?.body_md,
    )
  )
}

// As in Broadcast.vue: a refetch only replaces fields the user hasn't
// edited since the last fill, so a save never loses typing.
let synced: Sequence | undefined
watch(
  sequence,
  (loaded) => {
    if (!loaded) return
    const fresh = synced?.id !== loaded.id
    if (fresh || name.value === synced?.name) name.value = loaded.name
    if (fresh || trigger.value === synced?.trigger) trigger.value = loaded.trigger
    if (fresh || enabled.value === synced?.enabled) enabled.value = loaded.enabled
    if (fresh || tracking.value === synced?.tracking) tracking.value = loaded.tracking
    if (fresh || goalId.value === (synced?.goal_id ?? '')) goalId.value = loaded.goal_id ?? ''
    if (fresh || windowDays.value === synced?.goal_window_days) {
      windowDays.value = loaded.goal_window_days
    }
    if (fresh || (synced && sameSteps(steps.value, draftSteps(synced)))) {
      steps.value = draftSteps(loaded)
    }
    synced = loaded
  },
  { immediate: true },
)

const dirty = computed(() => {
  const current = sequence.value
  if (!current) return false
  return (
    name.value.trim() !== current.name ||
    trigger.value !== current.trigger ||
    enabled.value !== current.enabled ||
    tracking.value !== current.tracking ||
    goalId.value !== (current.goal_id ?? '') ||
    (goalId.value !== '' && windowDays.value !== current.goal_window_days) ||
    !sameSteps(steps.value, draftSteps(current))
  )
})

const triggerOptions: { value: SequenceTrigger; label: string }[] = [
  { value: 'on_join', label: 'When someone subscribes' },
  { value: 'manual', label: 'Only when enrolled by hand or the API' },
]

function addStep() {
  steps.value.push({
    key: `new-${nextKey++}`,
    delay_hours: steps.value.length === 0 ? 0 : 24,
    subject: '',
    body_md: '',
  })
}

function moveStep(index: number, by: -1 | 1) {
  const target = index + by
  const list = steps.value
  const [moved] = list.splice(index, 1)
  if (moved) list.splice(target, 0, moved)
}

function removeStep(index: number) {
  steps.value.splice(index, 1)
}

function waitText(value: number | string, first: boolean): string {
  const hours = numberOf(value)
  const after = first ? 'after enrolling' : 'after the step before'
  if (hours === 0) return first ? 'Sent right away' : 'Sent with the step before'
  if (hours % 24 === 0) {
    const days = hours / 24
    return `${formatNumber(days)} ${days === 1 ? 'day' : 'days'} ${after}`
  }
  return `${formatNumber(hours)} ${hours === 1 ? 'hour' : 'hours'} ${after}`
}

const { data: goals } = useGoals(
  () => props.workspaceId,
  () => props.projectId,
)
const goalName = computed(
  () => goals.value?.items.find((goal) => goal.id === sequence.value?.goal_id)?.name,
)
const goalOptions = computed(() => {
  const options = [
    { value: '', label: 'No goal' },
    ...(goals.value?.items ?? []).map((goal) => ({ value: goal.id, label: goal.name })),
  ]
  // A goal deleted in analytics, or analytics turned off, still shows.
  const saved = sequence.value?.goal_id
  if (saved && !options.some((option) => option.value === saved)) {
    options.push({ value: saved, label: 'Goal not found' })
  }
  return options
})

const counts = computed(() => sequence.value?.enrollments)
const facts = computed(() => {
  const current = sequence.value
  if (!current) return []
  return [
    { key: 'list', label: 'List', value: list.value?.name ?? '' },
    { key: 'enrolling', label: 'Enrolling', value: current.enabled ? 'On' : 'Off' },
    { key: 'tracking', label: 'Tracking', value: current.tracking ? 'On' : 'Off' },
    {
      key: 'goal',
      label: 'Goal',
      value: current.goal_id ? (goalName.value ?? 'Goal not found') : 'None',
    },
    { key: 'active', label: 'Active', value: formatNumber(counts.value?.active ?? 0) },
    { key: 'completed', label: 'Completed', value: formatNumber(counts.value?.completed ?? 0) },
    {
      key: 'left',
      label: 'Left',
      value: formatNumber((counts.value?.exited ?? 0) + (counts.value?.unsubscribed ?? 0)),
    },
  ]
})

const update = useUpdateSequence()
const remove = useDeleteSequence()
const enroll = useEnroll()
const exit = useExitEnrollment()

/** An emptied number input gives '' under v-model.number. */
function numberOf(value: number | string): number {
  return typeof value === 'number' && Number.isFinite(value) ? value : 0
}

/**
 * The goal fields that changed. An unchanged goal stays out of the body, so
 * a goal deleted in analytics doesn't fail the save. The window input is
 * hidden without a goal, so then the stored window stays.
 */
function goalChanges(): { goal_id?: string | null; goal_window_days?: number } {
  const current = sequence.value
  const goal = goalId.value || null
  return {
    ...(goal !== (current?.goal_id ?? null) ? { goal_id: goal } : {}),
    ...(goal ? { goal_window_days: numberOf(windowDays.value) } : {}),
  }
}

function save() {
  return runAction({
    run: async () => {
      const saved = await update.mutateAsync({
        path: { workspace_id: props.workspaceId, sequence_id: props.sequenceId },
        body: {
          name: name.value.trim(),
          trigger: trigger.value,
          enabled: enabled.value,
          tracking: tracking.value,
          ...goalChanges(),
          steps: steps.value.map((step) => ({
            id: step.id ?? null,
            delay_hours: numberOf(step.delay_hours),
            subject: step.subject.trim(),
            body_md: step.body_md,
          })),
        },
      })
      // New steps get their IDs here; a second save must send them, or
      // the server would add the same steps again.
      steps.value = draftSteps(saved)
      goalId.value = saved.goal_id ?? ''
      windowDays.value = saved.goal_window_days
      synced = saved
      return saved
    },
    success: 'Sequence saved',
  })
}

function onDelete() {
  return runAction({
    confirm: {
      title: `Delete “${sequence.value?.name ?? 'this sequence'}”?`,
      message:
        'Its steps and enrollments go away, and queued steps are not sent. The send log stays.',
      confirmLabel: 'Delete sequence',
    },
    run: async () => {
      await remove.mutateAsync({
        path: { workspace_id: props.workspaceId, sequence_id: props.sequenceId },
      })
      return true
    },
    success: 'Sequence deleted',
  }).then((deleted) => {
    if (deleted) {
      void router.push(`/w/${props.workspaceId}/p/${props.projectId}/mailing/sequences`)
    }
  })
}

const enrollOpen = ref(false)
const contactId = ref('')
const contactSearch = ref('')
const contactQuery = refDebounced(contactSearch, 250)
// The picker lists the first page of matches; the search reaches the rest.
const { data: subscribers } = useContacts(
  () => props.workspaceId,
  () => (enrollOpen.value ? (sequence.value?.list_id ?? null) : null),
  () => ({ status: 'subscribed', q: contactQuery.value }),
)
const enrolled = computed(
  () => new Set((enrollments.value?.items ?? []).map((enrollment) => enrollment.contact_id)),
)
const contactOptions = computed(() =>
  (subscribers.value?.items ?? [])
    .filter((contact) => !enrolled.value.has(contact.id))
    .map((contact) => ({ value: contact.id, label: contact.email })),
)
watch(contactOptions, (options) => {
  if (!enrollOpen.value) return
  if (!options.some((option) => option.value === contactId.value)) {
    contactId.value = options[0]?.value ?? ''
  }
})

function openEnroll() {
  contactSearch.value = ''
  contactId.value = contactOptions.value[0]?.value ?? ''
  enroll.reset()
  enrollOpen.value = true
}

async function onEnroll() {
  await enroll.mutateAsync({
    path: { workspace_id: props.workspaceId, sequence_id: props.sequenceId },
    body: { contact_id: contactId.value },
  })
  enrollOpen.value = false
}

function onExit(enrollment: Enrollment) {
  return runAction({
    confirm: {
      title: `Take ${enrollment.email} out of the sequence?`,
      message: 'They get no more steps from it. They stay on the list.',
      confirmLabel: 'Take out',
    },
    run: () =>
      exit.mutateAsync({
        path: {
          workspace_id: props.workspaceId,
          sequence_id: props.sequenceId,
          enrollment_id: enrollment.id,
        },
      }),
    success: `${enrollment.email} left the sequence`,
  })
}

const actions = computed(() => [{ label: 'Enroll contact', icon: UserPlus, run: openEnroll }])
const totalSteps = computed(() => sequence.value?.steps.length ?? 0)
const enrollmentColumns = [
  { key: 'email', label: 'Email' },
  { key: 'status', label: 'Status' },
  { key: 'steps', label: 'Steps' },
  { key: 'next', label: 'Next step' },
  { key: 'enrolled', label: 'Enrolled' },
  { key: 'converted', label: 'Converted' },
  { key: 'actions', label: 'Actions', hidden: true, class: 'w-16 text-right' },
]
const logColumns = [
  { key: 'to', label: 'To' },
  { key: 'subject', label: 'Subject' },
  { key: 'status', label: 'Status' },
  { key: 'sent', label: 'Sent' },
  { key: 'error', label: 'Note' },
]
</script>

<template>
  <TabPage
    :title="sequence?.name ?? ''"
    description="Timed mails each enrolled contact gets in order. Edits apply to steps a contact hasn't reached."
  >
    <template #actions>
      <DetailActions
        v-if="sequence"
        :actions="actions"
        :save="{ form: 'sequence-form', dirty, pending: update.asyncStatus.value === 'loading' }"
      >
        <template #menu>
          <MenuItem danger @select="onDelete">
            <Trash2 class="size-4" aria-hidden="true" />Delete sequence
          </MenuItem>
        </template>
      </DetailActions>
    </template>
    <ErrorAlert v-if="sequenceError" :error="sequenceError" />
    <template v-else-if="sequence">
      <DescriptionList :items="facts" />

      <form id="sequence-form" class="flex flex-col gap-8" @submit.prevent="save">
        <Card title="Settings">
          <div class="flex flex-col gap-4">
            <Field label="Name">
              <input v-model="name" name="sequence-name" required class="input w-full" />
            </Field>
            <Field label="Starts" hint="A change applies to contacts who subscribe after it.">
              <Select
                v-model="trigger"
                :options="triggerOptions"
                label="Starts"
                name="sequence-trigger"
              />
            </Field>
            <Checkbox v-model="enabled" label="Enroll new contacts" />
            <p class="text-sm text-base-content/70">
              Switching it off stops new enrollments. Contacts already in the sequence go on.
            </p>
            <Checkbox v-model="tracking" label="Track opens and clicks" />
            <p class="text-sm text-base-content/70">
              Step mails sent from now on carry a tracking image and links that pass through bizkit,
              which note the first open and click of each mail. Contacts can turn it off from their
              manage page.
            </p>
            <Field
              label="Conversion goal"
              hint="A run converts when its contact reaches this analytics goal. Analytics matches the person by their email trait, so only people identified with an email count."
            >
              <Select
                v-model="goalId"
                :options="goalOptions"
                label="Conversion goal"
                name="sequence-goal"
              />
            </Field>
            <Field
              v-if="goalId"
              label="Counts for"
              width="md"
              hint="Days after a run starts, 1 to 90. Changing the goal starts the count over."
            >
              <input
                v-model.number="windowDays"
                type="number"
                min="1"
                max="90"
                required
                name="sequence-goal-window"
                class="input w-full"
              />
            </Field>
          </div>
        </Card>

        <PageSection
          title="Steps"
          description="{{ name }} and {{ email }} fill in. Each mail has the list's footer and unsubscribe link."
        >
          <p v-if="steps.length === 0" class="text-sm text-base-content/70">
            No steps yet. Add the first mail.
          </p>
          <Timeline v-else label="Steps">
            <TimelineItem v-for="(step, index) in steps" :key="step.key" :number="index + 1">
              <template #chip>
                <Clock class="size-3.5" aria-hidden="true" />{{
                  waitText(step.delay_hours, index === 0)
                }}
              </template>
              <fieldset
                class="flex min-w-0 flex-col gap-3 rounded-box border border-base-300 bg-base-100 p-4"
                :aria-label="`Step ${index + 1}`"
              >
                <div class="flex items-center justify-between gap-2">
                  <span class="truncate font-medium">{{ step.subject.trim() || 'New step' }}</span>
                  <div class="flex shrink-0 gap-1">
                    <button
                      type="button"
                      class="btn btn-square btn-ghost btn-sm"
                      :aria-label="`Move step ${index + 1} up`"
                      :disabled="index === 0"
                      @click="moveStep(index, -1)"
                    >
                      <ArrowUp class="size-4" aria-hidden="true" />
                    </button>
                    <button
                      type="button"
                      class="btn btn-square btn-ghost btn-sm"
                      :aria-label="`Move step ${index + 1} down`"
                      :disabled="index === steps.length - 1"
                      @click="moveStep(index, 1)"
                    >
                      <ArrowDown class="size-4" aria-hidden="true" />
                    </button>
                    <button
                      type="button"
                      class="btn btn-square btn-ghost btn-sm"
                      :aria-label="`Remove step ${index + 1}`"
                      @click="removeStep(index)"
                    >
                      <Trash2 class="size-4" aria-hidden="true" />
                    </button>
                  </div>
                </div>
                <Field label="Wait (hours)">
                  <input
                    v-model.number="step.delay_hours"
                    type="number"
                    min="0"
                    max="8760"
                    required
                    :name="`step-${index}-delay`"
                    class="input w-32"
                  />
                </Field>
                <Field label="Subject">
                  <input
                    v-model="step.subject"
                    required
                    :name="`step-${index}-subject`"
                    class="input w-full"
                  />
                </Field>
                <Field label="Body" hint="Markdown.">
                  <textarea
                    v-model="step.body_md"
                    rows="6"
                    :name="`step-${index}-body`"
                    class="textarea w-full font-mono text-sm"
                  ></textarea>
                </Field>
              </fieldset>
            </TimelineItem>
          </Timeline>
          <div>
            <button type="button" class="btn gap-1.5 btn-sm" @click="addStep">
              <Plus class="size-4" aria-hidden="true" />Add step
            </button>
          </div>
        </PageSection>
      </form>

      <PageSection title="Enrollments">
        <template #description>
          The newest {{ ROWS_SHOWN }}
          {{
            enrollmentFilter === 'converted'
              ? 'runs that reached the goal'
              : 'contacts in this sequence'
          }}.
        </template>
        <template #actions>
          <Select
            v-model="enrollmentFilter"
            :options="enrollmentFilterOptions"
            label="Show"
            size="toolbar"
            name="enrollment-filter"
          />
        </template>
        <DataTable
          :columns="enrollmentColumns"
          :rows="enrollments?.items"
          :row-key="(e) => e.id"
          :loading="enrollmentsPending"
          :error="enrollmentsError"
          label="Enrollments"
          :empty="
            enrollmentFilter === 'converted'
              ? {
                  icon: Users,
                  title: 'No conversions yet',
                  message: sequence.goal_id
                    ? 'Runs show here once their contact reaches the goal.'
                    : 'Pick a conversion goal in the settings.',
                }
              : {
                  icon: Users,
                  title: 'Nobody enrolled yet',
                  message:
                    sequence.trigger === 'on_join'
                      ? 'Contacts enroll when they subscribe while enrolling is on.'
                      : 'Enroll subscribed contacts by hand or through the API.',
                }
          "
        >
          <template #cell-email="{ row }"
            ><span class="text-sm font-medium">{{ row.email }}</span></template
          >
          <template #cell-status="{ row }"><StatusBadge :status="row.status" /></template>
          <template #cell-steps="{ row }"
            ><span class="text-sm tabular-nums"
              >{{ formatNumber(row.steps_done) }} of {{ formatNumber(totalSteps) }}</span
            ></template
          >
          <template #cell-next="{ row }"
            ><span class="text-sm whitespace-nowrap">{{
              formatDateTime(row.next_run_at)
            }}</span></template
          >
          <template #cell-enrolled="{ row }"
            ><span class="text-sm whitespace-nowrap">{{
              formatDate(row.created_at)
            }}</span></template
          >
          <template #cell-converted="{ row }"
            ><span class="text-sm whitespace-nowrap">{{
              row.converted_at ? formatDate(row.converted_at) : ''
            }}</span></template
          >
          <template #cell-actions="{ row }">
            <div v-if="row.status === 'active'" class="flex justify-end">
              <button
                type="button"
                class="btn btn-square btn-ghost btn-sm"
                :aria-label="`Take ${row.email} out`"
                @click="onExit(row)"
              >
                <LogOut class="size-4" aria-hidden="true" />
              </button>
            </div>
          </template>
        </DataTable>
      </PageSection>

      <PageSection title="Send log">
        <template #description>
          The newest {{ ROWS_SHOWN }} step mails. A script or a contact leaving can skip a step.
        </template>
        <DataTable
          :columns="logColumns"
          :rows="deliveries?.items"
          :row-key="(d) => d.id"
          :loading="deliveriesPending"
          :error="deliveriesError"
          label="Send log"
          :empty="{
            icon: Inbox,
            title: 'No mail yet',
            message: 'Each step mail shows here once it is queued.',
          }"
        >
          <template #cell-to="{ row }"
            ><span class="text-sm font-medium">{{ row.to_email }}</span></template
          >
          <template #cell-subject="{ row }"
            ><span class="text-sm">{{ row.subject }}</span></template
          >
          <template #cell-status="{ row }"><StatusBadge :status="row.status" /></template>
          <template #cell-sent="{ row }"
            ><span class="text-sm whitespace-nowrap">{{
              formatDateTime(row.sent_at)
            }}</span></template
          >
          <template #cell-error="{ row }"
            ><span class="text-sm text-base-content/80">{{ row.error ?? '' }}</span></template
          >
        </DataTable>
      </PageSection>

      <EntitySections
        :workspace-id="workspaceId"
        :project-id="projectId"
        kind="mailing.sequence"
        :entity-id="sequence.id"
      />
    </template>

    <FormPanel
      :open="enrollOpen"
      variant="dialog"
      title="Enroll a contact"
      description="Subscribed contacts of the list who aren't in this sequence. The first step follows its wait."
      submit-label="Enroll"
      :pending="enroll.asyncStatus.value === 'loading'"
      :error="enroll.error.value"
      :disabled="contactId === ''"
      @close="enrollOpen = false"
      @submit="onEnroll"
    >
      <Field label="Search">
        <input
          v-model="contactSearch"
          type="search"
          name="enroll-search"
          class="input w-full"
          placeholder="Address or name"
        />
      </Field>
      <p v-if="contactOptions.length === 0" class="text-sm text-base-content/80">
        No subscribed contact to enroll matches.
      </p>
      <Field v-else label="Contact">
        <Select
          v-model="contactId"
          :options="contactOptions"
          label="Contact"
          name="enroll-contact"
        />
      </Field>
    </FormPanel>
  </TabPage>
</template>
