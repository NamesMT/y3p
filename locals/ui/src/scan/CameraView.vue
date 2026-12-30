<script setup lang="ts">
import type { Key } from '@local/locales'
import type { CameraState, ReadProblem } from '../model'
import { t } from '@local/locales'
import { computed, ref, watch } from 'vue'
import { speak } from '../lib/speak'
import { Button, Notice } from '../parts'

/** What the camera sees, or why it is off, with the button for that. A part of a page or dialog. */
const { what, state, stream, scanned, problem } = defineProps<{
  what: 'google' | 'codes' | 'kit'
  state: CameraState
  /** While the state is `on` */
  stream?: MediaStream | null
  /** How many parts of an export were read */
  scanned?: number
  /** Of the last code */
  problem?: ReadProblem | null
}>()
const emit = defineEmits<{ start: [], stop: [] }>()

/** What stands where the picture of the camera would be, and the button. */
const notices = {
  off: ['scan.cameraOff', 'scan.start'],
  asking: ['scan.cameraAsking', 'common.cancel'],
  refused: ['scan.cameraRefused', 'common.tryAgain'],
  none: ['scan.cameraNone', 'common.tryAgain'],
  inUse: ['scan.cameraInUse', 'common.tryAgain'],
  stopped: ['scan.cameraStopped', 'scan.start'],
} as const satisfies Record<Exclude<CameraState, 'on'>, [Key, Key]>
const notice = computed(() => {
  if (state === 'on')
    return null
  const [title, button] = notices[state]
  return {
    title: t(title),
    text: t(`${title}Text`),
    button: t(button),
  }
})

/** A hand moves as in a mirror, unless the camera looks away from the user. */
const isMirrored = computed(() => stream?.getVideoTracks()[0]?.getSettings().facingMode !== 'environment')

const advice = computed(() => t(({
  google: 'scan.adviceGoogle',
  codes: 'scan.adviceCodes',
  kit: 'scan.adviceKit',
} as const)[what]))
const showsAdvice = ref(false)
// After 5 seconds in which nothing was read
watch(() => [state, scanned, problem], (_now, _before, onCleanup) => {
  showsAdvice.value = false
  if (state !== 'on')
    return
  const timer = setTimeout(() => {
    showsAdvice.value = true
    speak(advice.value)
  }, 5000)
  onCleanup(() => clearTimeout(timer))
}, { immediate: true })
</script>

<template>
  <template v-if="!notice">
    <div class="relative overflow-hidden rounded-ctl bg-black forced-color-adjust-none">
      <video
        :srcObject="stream"
        autoplay
        muted
        playsinline
        :aria-label="t('scan.cameraPicture')"
        class="block aspect-video max-h-[55vh] w-full object-contain"
        :class="isMirrored && '-scale-x-100'"
      />
      <div class="absolute inset-0 m-auto aspect-square h-4/5 border-2 border-[#f2b62b] rounded-ctl border-dashed" />
    </div>
    <div class="flex flex-wrap items-center justify-between gap-2.5">
      <strong class="font-650">{{ t('scan.cameraOn') }}</strong>
      <Button kind="quiet" @click="emit('stop')">
        {{ t('scan.stop') }}
      </Button>
    </div>
    <p>
      <slot>{{ t('scan.hold') }}</slot>
    </p>
    <Notice v-if="showsAdvice" id="advice" :title="t('scan.adviceTitle')">
      {{ advice }}
    </Notice>
  </template>
  <Notice v-else :warning="state === 'refused' || state === 'none' || state === 'inUse'" :title="notice.title">
    {{ notice.text }}
    <template #actions>
      <Button v-if="state === 'asking'" kind="quiet" @click="emit('stop')">
        {{ notice.button }}
      </Button>
      <Button v-else @click="emit('start')">
        {{ notice.button }}
      </Button>
    </template>
  </Notice>
</template>
