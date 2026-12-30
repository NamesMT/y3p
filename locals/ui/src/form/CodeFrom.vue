<script setup lang="ts">
import type { CameraState, FoundCode, ReadProblem } from '../model'
import { t } from '@local/locales'
import { computed, ref, watch } from 'vue'
import Choice from '../import/Choice.vue'
import OpenFile from '../import/OpenFile.vue'
import ProblemNotice from '../import/ProblemNotice.vue'
import { problemTitle } from '../import/texts'
import { Button, Dialog, Field, Textarea } from '../parts'
import CameraView from '../scan/CameraView.vue'

/** Reads the setup key for a form from a picture, with the camera, or from a setup link. When it is done, the app closes this. */
const { from, codes = [], camera = 'off' } = defineProps<{
  from: 'picture' | 'link'
  /** The popup would close behind Chrome's window for files, and when Chrome asks for the camera. */
  inPopup?: boolean
  /** For a saved entry in the popup: there, `camera-start` leads to the full page, which reads a new entry. */
  noCamera?: boolean
  camera?: CameraState
  /** While the camera is `on` */
  stream?: MediaStream | null
  reading?: boolean
  problem?: ReadProblem | null
  /** Several in one picture: the user picks one. Those with a problem are only named. */
  codes?: readonly FoundCode[]
}>()
const emit = defineEmits<{
  cameraStart: []
  cameraStop: []
  picture: [picture: File]
  link: [link: string]
  /** Its place in `codes` */
  pick: [index: number]
}>()
const open = defineModel<boolean>('open', { required: true })

const listed = computed(() => codes.map(({ name, account, problem }, index) => ({
  index,
  name,
  account,
  problem: problem && problemTitle(problem),
})))
const usable = computed(() => listed.value.filter(({ problem }) => !problem))
const others = computed(() => listed.value.filter(({ problem }) => problem))

const link = ref('')
watch(open, () => {
  link.value = ''
})
const title = computed(() => codes.length
  ? t('form.codesFound', { number: codes.length })
  : from === 'picture'
    ? t('form.readPicture')
    : t('form.pasteLink'))

function paste(event: ClipboardEvent) {
  const picture = [
    ...event.clipboardData?.files ?? [],
  ].find(({ type }) => type.startsWith('image/'))
  if (picture) {
    event.preventDefault()
    emit('picture', picture)
  }
}
watch(() => open.value && from === 'picture', (listens, _, onCleanup) => {
  if (!listens)
    return
  document.addEventListener('paste', paste)
  onCleanup(() => document.removeEventListener('paste', paste))
}, { immediate: true })
</script>

<template>
  <Dialog v-model:open="open" :title="title">
    <template v-if="codes.length">
      <p>{{ t('form.whichCode') }}</p>
      <ul class="grid gap-2.5">
        <li v-for="{ index, name, account } in usable" :key="index">
          <Choice :label="name || account || t('scan.unnamed')" :hint="(name && account) || undefined" @click="emit('pick', index)" />
        </li>
      </ul>
      <ul v-if="others.length" class="grid gap-1 text-small text-muted-foreground">
        <li v-for="{ index, name, problem: why } in others" :key="index" class="wrap-anywhere">
          {{ name ? t('form.codeProblem', { name, problem: why! }) : why }}
        </li>
      </ul>
    </template>
    <template v-else-if="from === 'picture'">
      <CameraView v-if="camera !== 'off'" what="codes" :state="camera" :stream="stream" :problem="problem" @start="emit('cameraStart')" @stop="emit('cameraStop')" />
      <template v-if="camera !== 'on' && camera !== 'asking'">
        <p>
          {{ inPopup
            ? t('form.pictureInPopup')
            : t('form.pictureAbout') }}
        </p>
        <div v-if="!inPopup || !noCamera" class="flex flex-wrap gap-2.5">
          <Button v-if="!noCamera && camera === 'off'" @click="emit('cameraStart')">
            {{ inPopup ? t('form.cameraOnPage') : t('scan.useCamera') }}
          </Button>
          <OpenFile v-if="!inPopup" kind="quiet" accept="image/png,image/jpeg,image/webp,image/gif" :loading="reading" @file="file => emit('picture', file)">
            {{ t('form.openPicture') }}
          </OpenFile>
        </div>
      </template>
    </template>
    <form v-else class="grid gap-3.5" @submit.prevent="emit('link', link)">
      <Field id="setup-link" :label="t('scan.link')" :hint="t('form.linkHint')">
        <Textarea v-model="link" />
      </Field>
      <Button type="submit" class="justify-self-start" :loading="reading" :disabled="!link.trim()">
        {{ t('scan.readLink') }}
      </Button>
    </form>
    <ProblemNotice :problem="problem" :not-link="t('form.notLink')" />
  </Dialog>
</template>
