<script setup lang="ts">
import type { CameraState, FormChanges, FoundCode, ReadProblem } from '@local/ui'
import type { Item } from '@y3p/import'
import type { Codes, Read } from './import/reader'
import { t } from '@local/locales'
import { CodeFrom, toast } from '@local/ui'
import { toUtf8 } from '@y3p/core'
import { onBeforeUnmount, ref, shallowRef, watch } from 'vue'
import { camera } from './import/camera'
import { changesOf, codesProblem, codesToPick, readProblem } from './import/join'
import { PICTURE_LIMIT, readOnce } from './import/reader'
import { wipe } from './vault/protocol'

/** Reads one code for the form that is open. The form keeps it, and nothing is saved here. */
const { inPopup } = defineProps<{ from: 'picture' | 'link', inPopup?: boolean, noCamera?: boolean }>()
const emit = defineEmits<{
  read: [changes: FormChanges]
  /** From the popup, to the camera on the full page */
  camera: []
}>()
const open = defineModel<boolean>('open', { required: true })

const reading = ref(false)
const problem = ref<ReadProblem | null>(null)
const cameraState = ref<CameraState>('off')
const stream = shallowRef<MediaStream | null>(null)
const codes = shallowRef<FoundCode[]>([])
/** In the order of the first `codes` */
let items: Item[] = []
let stop: AbortController | undefined

function drop(): void {
  stop?.abort()
  stop = undefined
  cameraState.value = 'off'
  stream.value = null
  reading.value = false
  problem.value = null
  wipe(items)
  items = []
  codes.value = []
}
watch(open, drop)
/** The toast has a name in it, so it goes with the form. */
let takeToast = () => {}
onBeforeUnmount(() => {
  drop()
  takeToast()
})

/** Only the last thing that the user gave counts. */
async function read(from: 'picture' | 'link', run: (signal: AbortSignal) => Promise<Codes | Read>): Promise<void> {
  drop()
  const mine = stop = new AbortController()
  reading.value = true
  let answer
  try {
    answer = await run(mine.signal)
  }
  catch {
    if (stop === mine)
      problem.value = 'failed'
    return
  }
  finally {
    if (stop === mine)
      reading.value = false
  }
  if (stop !== mine)
    return wipe(answer)
  if ('problem' in answer) {
    problem.value = readProblem(answer.problem, from)
  }
  else {
    take('codes' in answer
      ? answer.codes
      : [answer])
  }
}

/** `false`: there was nothing for the form, and `problem` says why. */
function take(read: Read[]): boolean {
  const found = read.flatMap(code => 'found' in code
    ? code.found
    : [])
  if (found.some(({ part }) => part)) {
    wipe(found)
    problem.value = 'export'
    return false
  }
  items = found.flatMap(({ entries }) => entries)
  if (!items.length) {
    problem.value = found.length
      ? 'unsupported'
      : codesProblem(read)
    return false
  }
  const all = codesToPick(read)
  if (all.length === 1)
    pick(0)
  else
    codes.value = all
  return true
}

async function startCamera(): Promise<void> {
  if (inPopup)
    return emit('camera')
  drop()
  const mine = stop = new AbortController()
  cameraState.value = 'asking'
  let end: Awaited<ReturnType<typeof camera>> = 'failed'
  try {
    end = await camera('login', (seen) => {
      stream.value = seen
      cameraState.value = 'on'
    }, take, mine.signal)
  }
  catch {}
  // Closed, stopped, or the form has the code already
  if (stop !== mine)
    return
  stop = undefined
  stream.value = null
  cameraState.value = end === 'read' || end === 'failed'
    ? 'off'
    : end
  if (end === 'failed')
    problem.value = 'failed'
}

function pick(index: number): void {
  const item = items[index]
  // A second click
  if (!item)
    return
  const changes = changesOf(item)
  drop()
  if (!changes) {
    problem.value = 'unsupported'
    return
  }
  emit('read', changes)
  open.value = false
  takeToast()
  // The form can have a name of its own.
  takeToast = toast(changes.name
    ? t('scan.filledInOf', { name: changes.name })
    : t('scan.filledIn'))
}

function readLink(link: string): Promise<void> {
  const text = toUtf8(link.trim())
  return read('link', signal => readOnce({ type: 'text', text }, PICTURE_LIMIT, signal)).finally(() => text.fill(0))
}
function readPicture(picture: Blob) {
  return read('picture', signal => readOnce({
    type: 'picture',
    want: 'login',
    from: 'file',
    picture,
  }, PICTURE_LIMIT, signal))
}
</script>

<template>
  <CodeFrom
    v-model:open="open"
    :from="from"
    :in-popup="inPopup"
    :no-camera="noCamera"
    :camera="cameraState"
    :stream="stream"
    :reading="reading"
    :problem="problem"
    :codes="codes"
    @camera-start="startCamera"
    @camera-stop="drop"
    @picture="readPicture"
    @link="readLink"
    @pick="pick"
  />
</template>
