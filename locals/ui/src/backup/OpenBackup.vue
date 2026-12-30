<script setup lang="ts">
import type { OpenProblem } from './texts'
import { t } from '@local/locales'
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue'
import { codeError, symbolsOf } from '../kit/code'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { Button, Field, SecretInput } from '../parts'
import { problemText, unreadable } from './texts'

/**
 * Opens a backup with a kit, typed or scanned. A strict kit comes first, and then the app sets `strict` to ask for its password too.
 */
const { file, strict = false, earlier = false, working = false, problem } = defineProps<{
  /** Its name. `null` before one is chosen. */
  file: string | null
  /** From the name of the file, so it is only a hint. */
  kitId?: string | null
  strict?: boolean
  /** It is no file of the user, but an earlier copy of a missing vault from this computer. */
  earlier?: boolean
  working?: boolean
  /** Of the last try. `null` before each new one. */
  problem?: OpenProblem | null
}>()
const emit = defineEmits<{
  /** Another file, or the first one */
  choose: []
  scan: []
  kit: [code: string]
  password: [password: string]
  /** The strict kit was the wrong one. */
  anotherKit: []
  cancel: []
}>()

const way = computed(() => strict
  ? 'strict'
  : 'kit')
/** What the problem is about. Beside another way it would be wrong. */
const triedWay = ref(way.value)
watch(() => problem, () => triedWay.value = way.value)

const code = ref('')
const password = ref('')
const isMissing = ref(false)
watch([code, password, way], () => isMissing.value = false)

const symbols = computed(() => symbolsOf(code.value).length)
const error = computed(() => {
  if (!isMissing.value)
    return undefined
  return way.value === 'kit'
    ? codeError(code.value)
    : t('common.typePassword')
})

const form = useTemplateRef('form')
async function focusField() {
  await nextTick()
  form.value?.querySelector('input')?.focus()
}
// The field changes, and the focus would be lost with the old one.
watch(way, focusField)
// To type again. An unreadable file has a page of its own.
watch(() => problem, problem => problem && !unreadable(problem) && focusField())

function open() {
  if (working)
    return
  isMissing.value = way.value === 'kit'
    ? !!codeError(code.value)
    : !password.value
  if (isMissing.value)
    return focusField()
  if (way.value === 'kit')
    emit('kit', code.value)
  else
    emit('password', password.value)
}
</script>

<template>
  <Sheet v-if="problem && unreadable(problem)" :title="t('backup.unreadable')" :context="t('start.restore')">
    <p>{{ problemText(problem, way) }}</p>
    <template #actions>
      <Button @click="$emit('choose')">
        {{ t('backup.chooseOther') }}
      </Button>
      <Button kind="quiet" data-back @click="$emit('cancel')">
        {{ t('common.cancel') }}
      </Button>
    </template>
  </Sheet>
  <Sheet v-else-if="file === null" :title="t('start.restore')" :context="t('backup.onThisDevice')">
    <p>
      {{ t('backup.chooseAbout') }}
    </p>
    <template #actions>
      <Button @click="$emit('choose')">
        {{ t('backup.choose') }}
      </Button>
      <Button kind="quiet" data-back @click="$emit('cancel')">
        {{ t('common.cancel') }}
      </Button>
    </template>
  </Sheet>
  <Sheet v-else :title="earlier ? t('backup.openEarlierTitle') : t('backup.openTitle')" :context="t('start.restore')">
    <div class="flex flex-wrap items-center justify-between gap-2.5 rounded-ctl bg-card p-4">
      <b class="min-w-0 font-650 wrap-anywhere">{{ file }}</b>
      <Button kind="link" :disabled="working" @click="$emit('choose')">
        {{ t('backup.chooseOther') }}
      </Button>
    </div>
    <form ref="form" class="grid gap-4" novalidate @submit.prevent="open">
      <template v-if="way === 'kit'">
        <p v-if="earlier">
          {{ t('backup.lastKit') }}
        </p>
        <p v-else>
          {{ kitId ? t('backup.kitOfThenNamed', { kit: kitId }) : t('backup.kitOfThen') }}
        </p>
        <Field :label="t('common.kitCode')" :hint="t('common.kitCodeHint', { number: symbols })" :error="error">
          <SecretInput v-model="code" />
        </Field>
        <Button kind="link" class="justify-self-start -my-1.5" :disabled="working" @click="$emit('scan')">
          {{ t('common.scanKit') }}
        </Button>
      </template>
      <template v-else>
        <p>
          {{ earlier ? t('backup.strictKitEarlier') : t('backup.strictKit') }}
        </p>
        <Field :label="t('common.masterPassword')" :error="error">
          <SecretInput v-model="password" />
        </Field>
        <Button kind="link" class="justify-self-start -my-1.5" :disabled="working" @click="$emit('anotherKit')">
          {{ t('common.anotherKit') }}
        </Button>
      </template>
      <Problem :title="t('backup.notOpened')" :text="problem && way === triedWay ? problemText(problem, way) : undefined" />
      <div class="mt-0.5 flex flex-wrap items-center gap-2.5">
        <Button type="submit" :loading="working">
          {{ earlier ? t('backup.openCopy') : t('backup.open') }}
        </Button>
        <Button kind="quiet" data-back @click="$emit('cancel')">
          {{ t('common.cancel') }}
        </Button>
      </div>
      <p v-if="way === 'kit'" class="text-small text-muted-foreground">
        {{ t('backup.strictNext') }}
      </p>
    </form>
  </Sheet>
</template>
