<script setup lang="ts">
import type { LockAfter, VaultView } from '../model'
import { t } from '@local/locales'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, useId, useSlots, useTemplateRef, watch } from 'vue'
import Problem from '../lib/Problem.vue'
import { speak } from '../lib/speak'
import T from '../lib/T.vue'
import { Button, Field, Notice, SecretInput } from '../parts'
import AskAgain from './AskAgain.vue'
import { vaultName } from './texts'
import VaultSwitcher from './VaultSwitcher.vue'

/** Asks for the master password of a vault. It fills its place, in the popup and in the full page. */
const { vaults, current, unlocking = false, wrong = false, wait = 0, passkey = null } = defineProps<{
  /** All that can be opened, in their order */
  vaults: readonly VaultView[]
  /** The number of the one to unlock */
  current: number
  unlocking?: boolean
  /** The last try had the wrong password. */
  wrong?: boolean
  /** How many seconds the next try has to wait. Whoever counts them gives a new number each second. */
  wait?: number
  /** Why the last try could not check the password. Nothing before each new one. */
  problem?: string
  /**
   * A fingerprint or the like unlocks it here. `due`: this time, only the master password does. `unknown`: until the app
   * has looked.
   */
  passkey?: 'ready' | 'due' | 'unknown' | null
}>()
const emit = defineEmits<{
  unlock: [password: string]
  passkey: []
  switch: [number: number]
  /** "Use a recovery kit code" */
  recover: []
}>()
const lockAfter = defineModel<LockAfter>('lockAfter', { required: true })

const vault = computed(() => vaults.find(({ number }) => number === current)!)
const password = ref('')
const shown = ref(false)
const id = useId()
const slots = useSlots()
const heading = useTemplateRef('heading')

const about = computed(() => {
  if (vaults.length === 1)
    return t('lock.encrypted')
  return vault.value.name === null
    ? t('lock.namesLater')
    : t('lock.ownPassword')
})
const error = computed(() => {
  if (!wrong || unlocking)
    return undefined
  return vaults.length === 1
    ? t('lock.wrong')
    : t('lock.wrongVault')
})
const waiting = computed(() => t('lock.wait', { number: wait }))

/** Under a finger, the keyboard would cover what most people press then. */
const staysAway = () => (passkey === 'ready' || passkey === 'unknown') && matchMedia('(pointer: coarse)').matches
/** What had the focus when the field stayed without it */
let focused: Element | null = null
async function focus() {
  await nextTick()
  if (staysAway()) {
    focused = document.activeElement
    return
  }
  const field = document.getElementById(id) as HTMLInputElement | null
  field?.focus()
  // What is typed next replaces a wrong password.
  field?.select()
}
let stopSaying: (() => void) | undefined
onMounted(() => {
  stopSaying = speak(vaults.length === 1
    ? t('lock.locked')
    : t('common.lockedVault', {
        vault: vaultName(vault.value),
      }))
  if (slots.request)
    heading.value?.focus()
  else
    focus()
})
// It is not true any more.
onBeforeUnmount(() => stopSaying?.())
watch(() => current, () => {
  password.value = ''
  shown.value = false
  // The menu gives the focus back to its button first.
  setTimeout(focus)
})
// Not while the user does something else, such as choosing another vault.
watch(() => passkey, (_, before) => before === 'unknown' && focused && document.activeElement === focused && focus())
watch(error, (error) => {
  if (!error)
    return
  // The field says the error itself.
  if (wait > 0)
    speak(waiting.value)
  focus()
})

function submit() {
  if (unlocking)
    return
  // Enter in the empty field
  if (!password.value && passkey === 'ready')
    emit('passkey')
  else if (!wait && password.value)
    emit('unlock', password.value)
}
</script>

<!-- Under a finger it stands at the top, so that the keyboard of a phone covers neither the field nor the button. -->
<template>
  <div class="size-full flex flex-col overflow-y-auto px-5.5 py-5">
    <form data-unlock class="m-auto pointer-coarse:mt-0 max-w-105 w-full flex flex-col gap-3" @submit.prevent="submit">
      <div>
        <h1 ref="heading" :tabindex="$slots.request ? -1 : undefined" class="focus-visible:(shadow-none outline-none) flex flex-wrap items-baseline gap-x-[0.35em] text-title font-650 leading-tight">
          <T v-if="vaults.length > 1" k="lock.titleOf" :v="{ vault: vaultName(vault) }">
            <template #vault>
              <VaultSwitcher in-title :vaults="vaults" :current="current" @switch="$emit('switch', $event)" />
            </template>
          </T>
          <template v-else>
            {{ t('lock.title') }}
          </template>
        </h1>
        <slot name="request" />
        <p class="mt-2 text-small text-muted-foreground">
          {{ about }}
        </p>
      </div>
      <template v-if="passkey === 'ready'">
        <Button :disabled="unlocking" class="mt-1" @click="$emit('passkey')">
          {{ t('lock.passkey') }}
        </Button>
        <p class="text-center text-small text-muted-foreground">
          {{ t('lock.orPassword') }}
        </p>
      </template>
      <Notice v-else-if="passkey === 'due'" :title="t('lock.passkeyDue')">
        {{ t('lock.passkeyDueAbout') }}
      </Notice>
      <Field :id="id" :label="t('common.masterPassword')" :error="error">
        <SecretInput v-model="password" v-model:shown="shown" />
      </Field>
      <AskAgain v-model="lockAfter" :disabled="unlocking" />
      <Problem :title="t('lock.failed')" :text="problem" />
      <Button
        type="submit"
        :kind="wait || passkey === 'ready' ? 'quiet' : 'main'"
        :loading="unlocking"
        v-bind="(wait || unlocking) && { 'aria-disabled': true }"
        class="mt-1"
      >
        {{ unlocking ? t('lock.unlocking') : wait ? waiting : t('common.unlock') }}
      </Button>
      <Button kind="link" class="self-center" @click="$emit('recover')">
        {{ t('lock.recover') }}
      </Button>
      <slot name="alternative" />
    </form>
  </div>
</template>
