<script setup lang="ts">
import { t } from '@local/locales'
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue'
import { isCommon } from '../first-run/common'
import { passwordStrength } from '../first-run/password'
import Problem from '../lib/Problem.vue'
import { isolated } from '../lib/texts'
import { Button, Checkbox, Dialog, Notice } from '../parts'
import OwnerForm from './OwnerForm.vue'
import { addedText } from './texts'

/**
 * Puts the extra lock on an entry: first what it does and what not, then what `AskForEntry` asks. With `result`, it
 * says what the user should still do, and gives `done` at once if that is nothing.
 */
const { name, result = null } = defineProps<{
  /** Of the entry. Empty if it has none. */
  name: string
  vaultName: string
  hasPasskey?: boolean
  hasSitePasskey?: boolean
  /** Offer the extra lock for the other, unlocked entry of this account too. */
  companion?: 'passkey' | 'password'
  canUseKit?: boolean
  isBusy?: boolean
  /** What was given is right, and the entry is being changed: that can't be cancelled any more. */
  isFinal?: boolean
  /** Why the last try failed. Nothing before each new one. */
  error?: string
  /**
   * After it was locked: how many earlier copies on this device still have the secrets without the lock, and which of
   * them can be deleted. The others still open the vault with an old password or kit.
   */
  result?: { unsealedCopies: number, copies: string[] } | null
  /** Why the entry was not locked although `error` is empty, or why the last `deleteCopies` failed */
  problem?: string
}>()
const emit = defineEmits<{
  password: [password: string]
  kit: [code: string]
  passkey: []
  deleteCopies: []
  done: []
  cancel: []
}>()

const lockTogether = defineModel<boolean>('lockTogether', { default: true })
const isAsking = ref(false)
const isWeak = ref(false)
const title = computed(() => {
  if (result)
    return addedText(name)
  return name
    ? t('locked.addTitle', {
        name: isolated(name),
      })
    : t('locked.addTitleUnnamed')
})

/** The lock is only as strong as the master password. Nobody knows how strong that is before somebody types it. */
function usePassword(password: string) {
  isWeak.value = passwordStrength(password, isCommon) !== 'fine'
  emit('password', password)
}
function useOther(send: () => void) {
  isWeak.value = false
  send()
}

const end = useTemplateRef('end')
watch(() => result, async (result) => {
  if (!result)
    return
  if (!result.unsealedCopies && !isWeak.value) {
    emit('done')
    return
  }
  // The form had the focus.
  await nextTick()
  end.value?.querySelector('button')?.focus()
}, { immediate: true })
</script>

<template>
  <Dialog open :fixed="isFinal" :title="title" @update:open="result ? $emit('done') : $emit('cancel')">
    <template v-if="result">
      <Notice v-if="isWeak" warning :title="t('locked.weak')">
        {{ t('locked.weakAbout') }}
      </Notice>
      <Notice v-if="result.copies.length" warning :title="t('locked.copiesLeft', { number: result.copies.length })">
        {{ t('locked.copiesLeftAbout', { number: result.copies.length }) }}
        <template #actions>
          <Button kind="danger" :loading="isBusy" @click="$emit('deleteCopies')">
            {{ t('locked.deleteCopies', { number: result.copies.length }) }}
          </Button>
        </template>
      </Notice>
      <Notice v-if="result.unsealedCopies > result.copies.length" warning :title="t('locked.copiesLeft', { number: result.unsealedCopies - result.copies.length })">
        {{ t('locked.copiesNeeded') }}
      </Notice>
      <Problem :title="t('locked.notDeleted')" :text="problem" />
      <div ref="end">
        <Button :disabled="isBusy" data-back @click="$emit('done')">
          {{ t('common.done') }}
        </Button>
      </div>
    </template>
    <template v-else-if="isAsking">
      <Problem :title="t('locked.notAdded')" :text="problem" />
      <OwnerForm
        :vault-name="vaultName"
        :submit="t('locked.add')"
        :has-passkey="hasPasskey"
        :can-use-kit="canUseKit"
        :is-busy="isBusy"
        :is-final="isFinal"
        :error="error"
        @password="usePassword"
        @kit="code => useOther(() => $emit('kit', code))"
        @passkey="useOther(() => $emit('passkey'))"
        @cancel="$emit('cancel')"
      />
    </template>
    <div v-else class="grid gap-4 wrap-anywhere">
      <p>{{ t(companion || hasSitePasskey ? 'sitePasskeys.lockAbout' : 'locked.addAbout') }}</p>
      <p>{{ t('locked.addReadable') }}</p>
      <Checkbox
        v-if="companion"
        v-model="lockTogether"
        :label="t(companion === 'passkey' ? 'sitePasskeys.lockToo' : 'sitePasskeys.lockLoginToo')"
        :hint="lockTogether ? undefined : t('sitePasskeys.unlocked')"
      />
      <div>
        <h3 class="font-650">
          {{ t('locked.addLimits') }}
        </h3>
        <ul class="mt-1.25 grid list-disc gap-1.5 pl-5 text-muted-foreground">
          <li>{{ t('locked.addFiles') }}</li>
          <li>{{ t('locked.addSeen') }}</li>
        </ul>
      </div>
      <div class="flex flex-wrap gap-2.5">
        <Button @click="isAsking = true">
          {{ t('common.continue') }}
        </Button>
        <Button kind="quiet" data-back @click="$emit('cancel')">
          {{ t('common.cancel') }}
        </Button>
      </div>
    </div>
  </Dialog>
</template>
