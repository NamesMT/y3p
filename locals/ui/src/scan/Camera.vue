<script setup lang="ts">
import type { CameraState, ImportParts, ReadProblem } from '../model'
import { t } from '@local/locales'
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import OpenFile from '../import/OpenFile.vue'
import ProblemNotice from '../import/ProblemNotice.vue'
import { sourceName } from '../import/texts'
import Sheet from '../lib/Sheet.vue'
import { speak } from '../lib/speak'
import { Button, Field, Progress, Textarea } from '../parts'
import CameraView from './CameraView.vue'

/**
 * Scanning with the camera, or from a picture or link: a Google Authenticator export, setup codes of other
 * apps, or a recovery kit. The app starts and stops the camera, also when this page goes away.
 */
const { what, state, stream, parts, problem } = defineProps<{
  what: 'google' | 'codes' | 'kit'
  /** At the top, such as the name of the vault */
  context: string
  state: CameraState
  /** While the state is `on` */
  stream?: MediaStream | null
  parts?: ImportParts | null
  /** A picture or link is being read. */
  reading?: boolean
  problem?: ReadProblem | null
}>()
const emit = defineEmits<{
  start: []
  stop: []
  picture: [picture: File]
  link: [link: string]
  /** Forgets the parts that were scanned, for another export. */
  restart: []
  /** On to the list, without the parts that are missing */
  review: []
  back: []
}>()

const title = computed(() => {
  if (parts) {
    return t('scan.scanned', {
      number: parts.scanned.length,
      count: String(parts.count),
    })
  }
  return what === 'google'
    ? sourceName(what)
    : t(`scan.${what}Title`)
})
watch(() => parts?.scanned.length, now => now && speak(title.value))
const left = computed(() => parts
  ? parts.count - parts.scanned.length
  : 0)

const showsLink = ref(false)
const link = ref('')

function paste(event: ClipboardEvent) {
  const picture = [
    ...event.clipboardData?.files ?? [],
  ].find(({ type }) => type.startsWith('image/'))
  if (picture) {
    event.preventDefault()
    emit('picture', picture)
  }
}
onMounted(() => document.addEventListener('paste', paste))
onUnmounted(() => document.removeEventListener('paste', paste))
</script>

<!-- The key: with each state the button that was pressed goes away, and the focus goes to the title. -->
<template>
  <Sheet :key="state" counts :title="title" :context="context">
    <Progress v-if="parts" :steps="parts.count <= 20" :label="t('scan.progress')" :value="parts.scanned.length" :max="parts.count" />
    <p v-else-if="state !== 'on'">
      {{ t(`scan.${what}Intro`) }}
    </p>

    <CameraView :what="what" :state="state" :stream="stream" :scanned="parts?.scanned.length" :problem="problem" @start="emit('start')" @stop="emit('stop')">
      <template v-if="parts" #default>
        {{ left === 1 ? t('scan.showLast') : t('scan.showNext') }}
      </template>
    </CameraView>

    <ProblemNotice :problem="problem">
      <Button v-if="problem === 'otherExport'" kind="quiet" @click="emit('restart')">
        {{ t('scan.startAgain') }}
      </Button>
    </ProblemNotice>

    <div v-if="state !== 'on' && state !== 'asking'" class="grid gap-2.5">
      <div class="flex flex-wrap gap-2.5">
        <OpenFile kind="quiet" accept="image/png,image/jpeg,image/webp,image/gif" :loading="reading" @file="file => emit('picture', file)">
          {{ t('scan.openPicture') }}
        </OpenFile>
        <Button v-if="what !== 'kit'" kind="quiet" :aria-expanded="showsLink" @click="showsLink = !showsLink">
          {{ t('scan.pasteLink') }}
        </Button>
      </div>
      <form v-if="showsLink" class="grid gap-2.5" @submit.prevent="emit('link', link)">
        <Field id="link" :label="t('scan.link')" :hint="t('scan.linkHint')">
          <Textarea v-model="link" />
        </Field>
        <Button type="submit" kind="quiet" class="justify-self-start" :loading="reading" :disabled="!link.trim()">
          {{ t('scan.readLink') }}
        </Button>
      </form>
      <p class="text-small text-muted-foreground">
        {{ t('scan.pasteHint') }}
        <template v-if="what !== 'kit'">
          {{ t('scan.reviewLater') }}
        </template>
      </p>
    </div>
    <p v-else class="text-small text-muted-foreground">
      {{ t('scan.turnsOff') }}
    </p>

    <div class="flex flex-wrap items-center gap-2.5">
      <Button v-if="parts?.scanned.length" kind="quiet" @click="emit('review')">
        {{ left ? t('scan.withoutRest') : t('scan.review') }}
      </Button>
      <Button kind="quiet" data-back @click="emit('back')">
        {{ t('common.back') }}
      </Button>
    </div>
  </Sheet>
</template>
