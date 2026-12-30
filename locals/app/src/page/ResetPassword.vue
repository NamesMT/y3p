<script setup lang="ts">
import type { VaultView } from '@local/ui'
import type { Problems } from '../useProblems'
import type { Vaults } from '../vault/client'
import { t } from '@local/locales'
import { SetPassword, vaultName } from '@local/ui'
import { toUtf8 } from '@y3p/core'
import { computed, ref, shallowRef } from 'vue'
import { codeOf } from '../vault/protocol'
import { errorText } from '../vault/texts'

/** A new password for a vault that was opened with its kit. */
const { vaults, vault, problems } = defineProps<{ vaults: Vaults, vault: VaultView, problems: Problems }>()
defineEmits<{ done: [], cancel: [], export: [] }>()

const working = ref(false)
/** A function, so that it follows the language. */
const why = shallowRef<() => string>()
const problem = computed(() => why.value?.())
/** Undefined before saving, null if the save was confirmed without a reply. */
const deleted = ref<number | null>()
const oldCopyLeft = computed(() => vaults.problems.value.some(problem => problem.type === 'oldCopy' && problem.number === vault.number))

async function change(password: string) {
  working.value = true
  why.value = undefined
  try {
    const result = await vaults.resetPassword(vault.number, toUtf8(password))
    deleted.value = result.deleted
    if (result.onlyHere)
      problems.isOnlyHere(vault.number)
  }
  catch (error) {
    const code = codeOf(error)
    why.value = () => code === 'NotKnown'
      ? t('keys.resetUnknown')
      : errorText(code)
  }
  working.value = false
}

async function changeCopy() {
  working.value = true
  why.value = undefined
  await problems.act({ type: 'oldPasswordOpens' })
  if (oldCopyLeft.value)
    why.value = () => t('keys.closeOthers')
  working.value = false
}
</script>

<template>
  <SetPassword
    :vault="vaultName(vault)"
    :working="working"
    :problem="problem"
    :result="deleted === undefined ? null : { deleted, oldCopyLeft }"
    @change="change"
    @export="$emit('export')"
    @again="changeCopy"
    @done="$emit('done')"
    @later="$emit('cancel')"
  />
</template>
