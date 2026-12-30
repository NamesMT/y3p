<script setup lang="ts">
import type { Box, ReadProblem } from '../model'
import { t } from '@local/locales'
import { computed, onMounted, onUnmounted, shallowRef, useTemplateRef, watch } from 'vue'
import ProblemNotice from '../import/ProblemNotice.vue'
import Sheet from '../lib/Sheet.vue'
import { speak } from '../lib/speak'
import { Button, Progress } from '../parts'
import { boxBetween, firstBox, moved, resized } from './box'

/** Lets the user show where the code is, on our own picture of the page. */
const { picture, reading } = defineProps<{
  into: string
  /** `null` until it is here. Whoever gave it closes it, after this has another one or `null`. */
  picture: ImageBitmap | null
  /** It did not come, or was dropped. */
  gone?: boolean
  reading?: boolean
  /** Of the last box */
  problem?: ReadProblem | null
}>()
const emit = defineEmits<{
  /** In pixels of the picture */
  read: [box: Box]
  cancel: []
}>()

const canvas = useTemplateRef('canvas')
const area = useTemplateRef('area')
const size = shallowRef({ width: 1, height: 1 })
const box = shallowRef<Box>(firstBox(size.value))
let drag: { pointer: number, from: { x: number, y: number }, before: Box } | null = null

function show() {
  if (!picture || !canvas.value)
    return
  const { width, height } = picture
  size.value = { width, height }
  box.value = firstBox(picture)
  drag = null
  canvas.value.width = width
  canvas.value.height = height
  canvas.value.getContext('2d')!.drawImage(picture, 0, 0)
  area.value!.focus()
}
onMounted(show)
watch(() => picture, show, { flush: 'post' })

const percent = (part: number, whole: number) => `${part / whole * 100}%`
const place = computed(() => ({
  left: percent(box.value.x, size.value.width),
  top: percent(box.value.y, size.value.height),
  width: percent(box.value.width, size.value.width),
  height: percent(box.value.height, size.value.height),
}))

/** Where the mouse or finger is, in pixels of the picture */
function pointOf({ clientX, clientY }: PointerEvent) {
  const { x, y, width, height } = canvas.value!.getBoundingClientRect()
  return {
    x: (clientX - x) / width * size.value.width,
    y: (clientY - y) / height * size.value.height,
  }
}
function startDrawing(event: PointerEvent) {
  if (drag || event.button !== 0 || reading)
    return
  drag = {
    pointer: event.pointerId,
    from: pointOf(event),
    before: box.value,
  }
  area.value!.setPointerCapture(event.pointerId)
}
function draw(event: PointerEvent) {
  if (event.pointerId === drag?.pointer)
    box.value = boxBetween(drag.from, pointOf(event), size.value) ?? drag.before
}
function stopDrawing(event: PointerEvent) {
  if (event.pointerId !== drag?.pointer)
    return
  if (event.type === 'pointercancel')
    box.value = drag.before
  drag = null
}

const directions: Record<string, [right: number, down: number]> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
}
function useKey(event: KeyboardEvent) {
  if (event.ctrlKey || event.altKey || event.metaKey)
    return
  if (event.key === 'Enter') {
    event.preventDefault()
    read()
    return
  }
  const direction = directions[event.key]
  if (!direction || drag || reading)
    return
  event.preventDefault()
  const step = Math.max(1, Math.round(Math.max(size.value.width, size.value.height) / 100))
  const change = event.shiftKey
    ? resized
    : moved
  box.value = change(box.value, direction[0] * step, direction[1] * step, size.value)
  sayPlaceLater()
}

let timer: ReturnType<typeof setTimeout> | undefined
/** When no more keys come */
function sayPlaceLater() {
  clearTimeout(timer)
  timer = setTimeout(() => {
    const { left, top, width, height } = place.value
    const round = (text: string) => Math.round(Number.parseFloat(text))
    speak(t('scan.boxPlace', {
      left: round(left),
      top: round(top),
      width: round(width),
      height: round(height),
    }))
  }, 500)
}
onUnmounted(() => clearTimeout(timer))

function read() {
  if (!reading)
    emit('read', box.value)
}
</script>

<template>
  <Sheet
    :title="gone ? t('scan.boxGone') : t('scan.boxTitle')"
    :context="t('scan.boxContext', { vault: into })"
    :wide="!gone"
  >
    <template v-if="gone">
      <p>{{ t('scan.boxGoneText') }}</p>
    </template>
    <template v-else>
      <p>{{ t('scan.boxAbout') }}</p>
      <Progress v-if="!picture" :label="t('scan.boxWaiting')" :value="null" :max="1" />
      <div
        v-else
        id="picture"
        ref="area"
        role="application"
        tabindex="0"
        :aria-label="t('scan.box')"
        aria-describedby="box-help"
        class="relative mx-auto cursor-crosshair touch-none select-none overflow-hidden rounded-ctl"
        :style="{ width: `min(100%, ${size.width}px, ${size.width / size.height * 55}vh)`, aspectRatio: `${size.width} / ${size.height}` }"
        @pointerdown="startDrawing"
        @pointermove="draw"
        @pointerup="stopDrawing"
        @pointercancel="stopDrawing"
        @keydown="useKey"
      >
        <canvas ref="canvas" class="block size-full" />
        <div id="box" class="shadow-[0_0_0_1px_#17233a,0_0_0_200vmax_rgb(10_16_30/0.5)] absolute border-3 border-[#f2b62b] forced-color-adjust-none" :style="place" />
      </div>
      <p id="box-help" class="text-small text-muted-foreground">
        {{ t('scan.boxHelp') }}
      </p>
      <ProblemNotice
        :problem="reading ? null : problem"
        :nothing="t('scan.boxNothing')"
      />
    </template>
    <div class="flex flex-wrap gap-2.5">
      <Button v-if="!gone && picture" :loading="reading" @click="read">
        {{ t('scan.readBox') }}
      </Button>
      <Button kind="quiet" data-back @click="emit('cancel')">
        {{ gone ? t('common.close') : t('common.cancel') }}
      </Button>
    </div>
  </Sheet>
</template>
