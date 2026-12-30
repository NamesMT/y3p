<script setup lang="ts">
import type { VaultView } from '@local/ui'
import type { Problems } from './useProblems'
import { StoreProblem, vaultName } from '@local/ui'
import { computed } from 'vue'

/** What the store found, in place of all vaults or of the current one. */
const { problems, vault } = defineProps<{ problems: Problems, vault: VaultView | null, inside?: boolean, working?: boolean, failure?: string }>()
defineEmits<{ take: [which: 'copy' | 'database'], restore: [], earlier: [], forget: [] }>()

const problem = computed(() => problems.ofDevice.value ?? problems.ofVault.value)
const name = computed(() => vault && !problems.ofDevice.value
  ? vaultName(vault)
  : null)
</script>

<template>
  <StoreProblem
    v-if="problem"
    :key="`${name} ${problem.state}`"
    :vault="name"
    :problem="problem"
    :inside="inside"
    :working="working || problems.isReplacing.value"
    :failure="failure ?? problems.failure.value"
    @take="which => $emit('take', which)"
    @restore="$emit('restore')"
    @earlier="$emit('earlier')"
    @forget="$emit('forget')"
    @retry="problems.retry"
    @read="problems.read"
    @replace="problems.replace"
  />
</template>
