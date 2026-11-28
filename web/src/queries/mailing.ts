import { useMutation, useQuery } from '@pinia/colada'
import { useIntervalFn } from '@vueuse/core'
import type { MaybeRefOrGetter } from 'vue'
import { onScopeDispose, toValue, watch } from 'vue'

import {
  mailingAddressesEraseMutation,
  mailingBroadcastsCancelMutation,
  mailingBroadcastsCreateMutation,
  mailingBroadcastsDeleteMutation,
  mailingBroadcastsGetQuery,
  mailingBroadcastsListQuery,
  mailingBroadcastsResendMutation,
  mailingBroadcastsResumeMutation,
  mailingBroadcastsSendMutation,
  mailingBroadcastsTestMutation,
  mailingBroadcastsUpdateMutation,
  mailingContactsCreateMutation,
  mailingContactsDeleteMutation,
  mailingContactsListQuery,
  mailingListsAudienceMutation,
  mailingContactsUnsubscribeMutation,
  mailingContactsUpdateMutation,
  mailingDeliveriesListQuery,
  mailingEnrollmentsCreateMutation,
  mailingEnrollmentsExitMutation,
  mailingEnrollmentsListQuery,
  mailingFormsListQuery,
  mailingListsCreateMutation,
  mailingListsDeleteMutation,
  mailingListsGetQuery,
  mailingListsListQuery,
  mailingListsUpdateMutation,
  mailingPreviewMutation,
  mailingSequencesCreateMutation,
  mailingSequencesDeleteMutation,
  mailingSequencesGetQuery,
  mailingSequencesListQuery,
  mailingSequencesReportQuery,
  mailingSequencesUpdateMutation,
  mailingSuppressionsCreateMutation,
  mailingSuppressionsDeleteMutation,
  mailingSuppressionsListQuery,
} from '@/api/gen/@pinia/colada.gen'
import { mailingAddressesExport } from '@/api/gen/sdk.gen'
import type {
  AddressExport,
  AttributeCondition,
  Attributes,
  AttributeValue,
  Broadcast,
  BroadcastStatus,
  Contact,
  ContactStatus,
  DeliveryEvent,
  DeliveryStatus,
  Enrollment,
  EnrollmentStatus,
  MailDelivery,
  MailingList,
  Preview,
  Segment,
  Sequence,
  SequenceReport,
  SequenceTotals,
  SequenceStep,
  SequenceTrigger,
  Suppression,
  SuppressionReason,
} from '@/api/gen/types.gen'

import type { DayRange } from '@/lib/range'

import { useInvalidate } from './keys'

export type {
  AddressExport,
  AttributeCondition,
  Attributes,
  AttributeValue,
  Broadcast,
  BroadcastStatus,
  Contact,
  ContactStatus,
  DeliveryEvent,
  DeliveryStatus,
  Enrollment,
  EnrollmentStatus,
  MailDelivery,
  MailingList,
  Preview,
  Segment,
  Sequence,
  SequenceReport,
  SequenceTotals,
  SequenceStep,
  SequenceTrigger,
  Suppression,
  SuppressionReason,
}

const LIST_QUERIES = ['mailingListsList', 'mailingListsGet']
const CONTACT_QUERIES = ['mailingContactsList', 'mailingListsGet']
const BROADCAST_QUERIES = ['mailingBroadcastsList', 'mailingBroadcastsGet']

/** The most contacts and deliveries a page lists. */
export const ROWS_SHOWN = 100

export function useMailingLists(
  workspaceId: MaybeRefOrGetter<string>,
  projectId: MaybeRefOrGetter<string>,
  enabled: MaybeRefOrGetter<boolean> = true,
) {
  return useQuery(() => ({
    ...mailingListsListQuery({
      path: { workspace_id: toValue(workspaceId) },
      query: { project_id: toValue(projectId) },
    }),
    enabled: toValue(enabled),
  }))
}

/** One list with its counts; idle until `listId` is set. */
export function useMailingList(
  workspaceId: MaybeRefOrGetter<string>,
  listId: MaybeRefOrGetter<string | null>,
) {
  return useQuery(() => ({
    ...mailingListsGetQuery({
      path: { workspace_id: toValue(workspaceId), list_id: toValue(listId) ?? '' },
    }),
    enabled: Boolean(toValue(listId)),
  }))
}

/** The project's forms a list can take addresses from. */
export function useMailingForms(
  workspaceId: MaybeRefOrGetter<string>,
  projectId: MaybeRefOrGetter<string>,
) {
  return useQuery(() =>
    mailingFormsListQuery({
      path: { workspace_id: toValue(workspaceId) },
      query: { project_id: toValue(projectId) },
    }),
  )
}

export function useCreateMailingList() {
  const invalidate = useInvalidate()
  return useMutation({
    ...mailingListsCreateMutation(),
    onSettled: () => invalidate(...LIST_QUERIES),
  })
}

export function useUpdateMailingList() {
  const invalidate = useInvalidate()
  return useMutation({
    ...mailingListsUpdateMutation(),
    onSettled: () => invalidate(...LIST_QUERIES),
  })
}

export function useDeleteMailingList() {
  const invalidate = useInvalidate()
  // Only the lists: the deleted list's page is still mounted, and refetching
  // it would flash a 404 before the page leaves.
  return useMutation({
    ...mailingListsDeleteMutation(),
    onSettled: () => invalidate('mailingListsList', 'mailingBroadcastsList'),
  })
}

/** A list's contacts; idle until `listId` is set. */
export function useContacts(
  workspaceId: MaybeRefOrGetter<string>,
  listId: MaybeRefOrGetter<string | null>,
  filter: MaybeRefOrGetter<{ status?: ContactStatus; q?: string }>,
) {
  return useQuery(() => {
    const { status, q } = toValue(filter)
    return {
      ...mailingContactsListQuery({
        path: { workspace_id: toValue(workspaceId), list_id: toValue(listId) ?? '' },
        query: { limit: ROWS_SHOWN, status, q: q?.trim() ? q.trim() : undefined },
      }),
      enabled: Boolean(toValue(listId)),
    }
  })
}

export function useAddContact() {
  const invalidate = useInvalidate()
  return useMutation({
    ...mailingContactsCreateMutation(),
    onSettled: () => invalidate(...CONTACT_QUERIES),
  })
}

export function useUpdateContact() {
  const invalidate = useInvalidate()
  return useMutation({
    ...mailingContactsUpdateMutation(),
    onSettled: () => invalidate(...CONTACT_QUERIES),
  })
}

/** Counts a list's subscribers that a segment matches. A POST, so it is a mutation. */
export function useAudience() {
  return useMutation(mailingListsAudienceMutation())
}

export function useUnsubscribeContact() {
  const invalidate = useInvalidate()
  return useMutation({
    ...mailingContactsUnsubscribeMutation(),
    onSettled: () => invalidate(...CONTACT_QUERIES),
  })
}

export function useDeleteContact() {
  const invalidate = useInvalidate()
  return useMutation({
    ...mailingContactsDeleteMutation(),
    onSettled: () => invalidate(...CONTACT_QUERIES),
  })
}

export function useBroadcasts(
  workspaceId: MaybeRefOrGetter<string>,
  projectId: MaybeRefOrGetter<string>,
) {
  return useQuery(() =>
    mailingBroadcastsListQuery({
      path: { workspace_id: toValue(workspaceId) },
      query: { project_id: toValue(projectId) },
    }),
  )
}

const SENDING_POLL_MS = 2_000

/** The longest delay `setTimeout` takes; longer ones fire at once. */
const MAX_TIMEOUT_MS = 2_147_483_647

/**
 * A broadcast; while it is sending, it refetches every two seconds, and a
 * scheduled one refetches once its `send_at` has passed, so an open page
 * sees it start.
 */
export function useBroadcast(
  workspaceId: MaybeRefOrGetter<string>,
  broadcastId: MaybeRefOrGetter<string>,
) {
  const query = useQuery(() =>
    mailingBroadcastsGetQuery({
      path: { workspace_id: toValue(workspaceId), broadcast_id: toValue(broadcastId) },
    }),
  )
  // A refetch cancels one in flight, and a mutation that awaits its
  // invalidation would then fail, so the poll skips a tick while loading.
  const poll = useIntervalFn(
    () => {
      if (query.asyncStatus.value !== 'loading') void query.refetch()
    },
    SENDING_POLL_MS,
    { immediate: false },
  )
  watch(
    () => query.data.value?.status === 'sending',
    (sending) => (sending ? poll.resume() : poll.pause()),
    { immediate: true },
  )
  let start: ReturnType<typeof setTimeout> | undefined
  const clearStart = () => clearTimeout(start)
  watch(
    () => (query.data.value?.status === 'scheduled' ? query.data.value.send_at : null),
    (sendAt) => {
      clearStart()
      if (!sendAt) return
      // At least a poll interval, so a start job running late doesn't spin.
      const wait = Math.max(Date.parse(sendAt) - Date.now() + 1_000, SENDING_POLL_MS)
      start = setTimeout(
        () => {
          if (query.asyncStatus.value !== 'loading') void query.refetch()
        },
        Math.min(wait, MAX_TIMEOUT_MS),
      )
    },
    { immediate: true },
  )
  onScopeDispose(clearStart)
  return query
}

export function useCreateBroadcast() {
  const invalidate = useInvalidate()
  return useMutation({
    ...mailingBroadcastsCreateMutation(),
    onSettled: () => invalidate(...BROADCAST_QUERIES),
  })
}

export function useUpdateBroadcast() {
  const invalidate = useInvalidate()
  return useMutation({
    ...mailingBroadcastsUpdateMutation(),
    onSettled: () => invalidate(...BROADCAST_QUERIES),
  })
}

export function useDeleteBroadcast() {
  const invalidate = useInvalidate()
  return useMutation({
    ...mailingBroadcastsDeleteMutation(),
    onSettled: () => invalidate('mailingBroadcastsList'),
  })
}

export function useSendBroadcast() {
  const invalidate = useInvalidate()
  return useMutation({
    ...mailingBroadcastsSendMutation(),
    onSettled: () => invalidate(...BROADCAST_QUERIES, 'mailingDeliveriesList'),
  })
}

/** Turns a scheduled broadcast back into a draft. */
export function useCancelBroadcast() {
  const invalidate = useInvalidate()
  return useMutation({
    ...mailingBroadcastsCancelMutation(),
    onSettled: () => invalidate(...BROADCAST_QUERIES),
  })
}

/** Sends the mail a paused broadcast held back. */
export function useResumeBroadcast() {
  const invalidate = useInvalidate()
  return useMutation({
    ...mailingBroadcastsResumeMutation(),
    onSettled: () => invalidate(...BROADCAST_QUERIES, 'mailingDeliveriesList'),
  })
}

/** Queues a sent broadcast's failed deliveries again. */
export function useResendBroadcast() {
  const invalidate = useInvalidate()
  return useMutation({
    ...mailingBroadcastsResendMutation(),
    onSettled: () => invalidate('mailingBroadcastsGet', 'mailingDeliveriesList'),
  })
}

export function useTestBroadcast() {
  return useMutation(mailingBroadcastsTestMutation())
}

export function usePreview() {
  return useMutation(mailingPreviewMutation())
}

/** A broadcast's send log. */
export function useDeliveries(
  workspaceId: MaybeRefOrGetter<string>,
  broadcastId: MaybeRefOrGetter<string>,
) {
  return useQuery(() =>
    mailingDeliveriesListQuery({
      path: { workspace_id: toValue(workspaceId) },
      query: { broadcast_id: toValue(broadcastId), limit: ROWS_SHOWN },
    }),
  )
}

const SEQUENCE_QUERIES = ['mailingSequencesList', 'mailingSequencesGet', 'mailingSequencesReport']
const ENROLLMENT_QUERIES = [
  'mailingEnrollmentsList',
  'mailingSequencesGet',
  'mailingSequencesReport',
  'mailingDeliveriesList',
]

export function useSequences(
  workspaceId: MaybeRefOrGetter<string>,
  projectId: MaybeRefOrGetter<string>,
) {
  return useQuery(() =>
    mailingSequencesListQuery({
      path: { workspace_id: toValue(workspaceId) },
      query: { project_id: toValue(projectId) },
    }),
  )
}

export function useSequence(
  workspaceId: MaybeRefOrGetter<string>,
  sequenceId: MaybeRefOrGetter<string>,
) {
  return useQuery(() =>
    mailingSequencesGetQuery({
      path: { workspace_id: toValue(workspaceId), sequence_id: toValue(sequenceId) },
    }),
  )
}

export function useCreateSequence() {
  const invalidate = useInvalidate()
  return useMutation({
    ...mailingSequencesCreateMutation(),
    onSettled: () => invalidate(...SEQUENCE_QUERIES),
  })
}

export function useUpdateSequence() {
  const invalidate = useInvalidate()
  return useMutation({
    ...mailingSequencesUpdateMutation(),
    onSettled: () => invalidate(...SEQUENCE_QUERIES),
  })
}

export function useDeleteSequence() {
  const invalidate = useInvalidate()
  // Only the list, as with mailing lists: the deleted sequence's page is
  // still mounted.
  return useMutation({
    ...mailingSequencesDeleteMutation(),
    onSettled: () => invalidate('mailingSequencesList'),
  })
}

/** A sequence's newest runs; `converted` keeps the runs that reached its goal. */
export function useEnrollments(
  workspaceId: MaybeRefOrGetter<string>,
  sequenceId: MaybeRefOrGetter<string>,
  converted: MaybeRefOrGetter<boolean> = false,
) {
  return useQuery(() =>
    mailingEnrollmentsListQuery({
      path: { workspace_id: toValue(workspaceId), sequence_id: toValue(sequenceId) },
      query: { limit: ROWS_SHOWN, ...(toValue(converted) ? { converted: true } : {}) },
    }),
  )
}

export function useEnroll() {
  const invalidate = useInvalidate()
  return useMutation({
    ...mailingEnrollmentsCreateMutation(),
    onSettled: () => invalidate(...ENROLLMENT_QUERIES),
  })
}

export function useExitEnrollment() {
  const invalidate = useInvalidate()
  return useMutation({
    ...mailingEnrollmentsExitMutation(),
    onSettled: () => invalidate(...ENROLLMENT_QUERIES),
  })
}

/** A sequence's step deliveries. */
export function useSequenceDeliveries(
  workspaceId: MaybeRefOrGetter<string>,
  sequenceId: MaybeRefOrGetter<string>,
) {
  return useQuery(() =>
    mailingDeliveriesListQuery({
      path: { workspace_id: toValue(workspaceId) },
      query: { sequence_id: toValue(sequenceId), limit: ROWS_SHOWN },
    }),
  )
}

/** A sequence's numbers over a range of UTC days. */
export function useSequenceReport(
  workspaceId: MaybeRefOrGetter<string>,
  sequenceId: MaybeRefOrGetter<string>,
  range: MaybeRefOrGetter<DayRange>,
  compare: MaybeRefOrGetter<boolean>,
) {
  return useQuery(() => {
    const { from, to } = toValue(range)
    return mailingSequencesReportQuery({
      path: { workspace_id: toValue(workspaceId), sequence_id: toValue(sequenceId) },
      query: { from, to, compare: toValue(compare) },
    })
  })
}

/** The workspace's suppressed addresses, by address. */
export function useSuppressions(
  workspaceId: MaybeRefOrGetter<string>,
  filter: MaybeRefOrGetter<{ reason?: SuppressionReason; q?: string }>,
) {
  return useQuery(() => {
    const { reason, q } = toValue(filter)
    return mailingSuppressionsListQuery({
      path: { workspace_id: toValue(workspaceId) },
      query: { limit: ROWS_SHOWN, reason, q: q?.trim() ? q.trim() : undefined },
    })
  })
}

export function useAddSuppression() {
  const invalidate = useInvalidate()
  return useMutation({
    ...mailingSuppressionsCreateMutation(),
    onSettled: () => invalidate('mailingSuppressionsList'),
  })
}

export function useRemoveSuppression() {
  const invalidate = useInvalidate()
  return useMutation({
    ...mailingSuppressionsDeleteMutation(),
    onSettled: () => invalidate('mailingSuppressionsList'),
  })
}

/**
 * Fetches everything mailing holds on an address in the workspace and hands
 * it to the browser as a JSON download.
 */
export async function downloadAddressExport(
  workspaceId: string,
  email: string,
): Promise<AddressExport> {
  const { data } = await mailingAddressesExport({
    path: { workspace_id: workspaceId },
    body: { email },
    throwOnError: true,
  })
  const json = JSON.stringify(data, null, 2)
  const url = URL.createObjectURL(new Blob([json], { type: 'application/json' }))
  const link = document.createElement('a')
  link.href = url
  link.download = `mailing-export-${data.email}.json`
  document.body.append(link)
  link.click()
  link.remove()
  // Revoking at once can cancel the download in some browsers.
  setTimeout(() => URL.revokeObjectURL(url), 10_000)
  return data
}

/** Erases an address from every list and the send log of the workspace. */
export function useEraseAddress() {
  const invalidate = useInvalidate()
  return useMutation({
    ...mailingAddressesEraseMutation(),
    onSettled: () =>
      invalidate(
        ...CONTACT_QUERIES,
        ...BROADCAST_QUERIES,
        'mailingListsList',
        'mailingDeliveriesList',
        'mailingEnrollmentsList',
        'mailingSuppressionsList',
      ),
  })
}
