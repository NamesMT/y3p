<script setup lang="ts">
import type { CameraState, ReadProblem } from '@local/ui'
import { Camera } from '@local/ui'
import { onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import { readProblem } from '../import/join'
import { readKitCamera, readKitPicture } from '../import/kit'
import { onComputerLock } from '../session/locking'

/**
 * Reads a recovery kit with the camera or from a picture. The code is never shown. Whoever gets it with `kit`
 * wipes it.
 */
defineProps<{ context: string }>()
const emit = defineEmits<{ kit: [kit: Uint8Array], back: [] }>()

const state = ref<CameraState>('off')
const stream = shallowRef<MediaStream | null>(null)
const reading = ref(false)
const problem = ref<ReadProblem | null>(null)

/** What is being read now, with either */
let current = new AbortController()
function stop() {
  current.abort()
  state.value = 'off'
  stream.value = null
  reading.value = false
}
function begin(): AbortSignal {
  stop()
  current = new AbortController()
  problem.value = null
  return current.signal
}

async function startCamera() {
  const signal = begin()
  state.value = 'asking'
  try {
    const answer = await readKitCamera((seen) => {
      stream.value = seen
      state.value = 'on'
    }, () => problem.value = 'notKit', signal)
    if (take(answer, signal))
      return
    const { end } = answer as Exclude<typeof answer, { kit: unknown }>
    stop()
    if (end === 'failed')
      problem.value = 'failed'
    else
      state.value = end
  }
  catch {
    // Stopped, or it broke off by itself.
    if (!signal.aborted) {
      stop()
      problem.value = 'failed'
    }
  }
}

async function openPicture(picture: Blob) {
  const signal = begin()
  reading.value = true
  try {
    const answer = await readKitPicture(picture, signal)
    if (take(answer, signal))
      return
    const { problem: why } = answer as Exclude<typeof answer, { kit: unknown }>
    stop()
    if (why === 'NoCode')
      problem.value = 'nothing'
    else if (why === 'NotKit')
      problem.value = 'notKit'
    else
      problem.value = readProblem(why, 'picture')
  }
  catch {
    if (!signal.aborted) {
      stop()
      problem.value = 'failed'
    }
  }
}

/** Whether there is nothing more to say. A kit that comes too late is wiped. */
function take(answer: object, signal: AbortSignal): boolean {
  if ('kit' in answer) {
    const kit = answer.kit as Uint8Array
    if (signal.aborted) {
      kit.fill(0)
    }
    else {
      stop()
      emit('kit', kit)
    }
    return true
  }
  return signal.aborted
}

// When the computer locks, the camera goes off, also without an open vault.
let stopListening: (() => void) | undefined
onMounted(() => {
  stopListening = onComputerLock(() => emit('back'))
})
onBeforeUnmount(() => {
  stopListening?.()
  stop()
})
</script>

<template>
  <Camera
    what="kit"
    :context="context"
    :state="state"
    :stream="stream"
    :reading="reading"
    :problem="problem"
    @start="startCamera"
    @stop="stop"
    @picture="openPicture"
    @back="$emit('back')"
  />
</template>
