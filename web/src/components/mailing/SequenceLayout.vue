<script setup lang="ts">
import { computed, useAttrs, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import TabLayout from '@/components/ui/TabLayout.vue'
import { useMailingList, useSequence } from '@/queries/mailing'

/** A sequence's tabs: Steps (the editor) and Overview. */
defineOptions({ inheritAttrs: false })
const props = defineProps<{ workspaceId: string; projectId: string; sequenceId: string }>()
const attrs = useAttrs()
const route = useRoute()
const router = useRouter()

const { data: sequence } = useSequence(
  () => props.workspaceId,
  () => props.sequenceId,
)
const { data: list } = useMailingList(
  () => props.workspaceId,
  () => sequence.value?.list_id ?? null,
)
// A link with another project's ID still opens the sequence, under its own project.
watch(list, (loaded) => {
  if (loaded && loaded.project_id !== props.projectId) {
    void router.replace({
      path: route.path.replace(`/p/${props.projectId}/`, `/p/${loaded.project_id}/`),
      query: route.query,
    })
  }
})

const tabs = computed(() => {
  const base = `/w/${props.workspaceId}/p/${props.projectId}/mailing/sequences/${props.sequenceId}`
  return [
    { label: 'Steps', to: base, exact: true },
    { label: 'Overview', to: `${base}/overview` },
  ]
})
const childProps = computed(() => ({
  ...attrs,
  workspaceId: props.workspaceId,
  projectId: props.projectId,
  sequenceId: props.sequenceId,
}))
</script>

<template>
  <TabLayout
    :tabs="tabs"
    label="Sequence pages"
    :child-props="childProps"
    :crumb="sequence?.name ?? ''"
  />
</template>
