<script setup lang="ts">
import type { Forms } from '@local/app/drafts'
import type { SavedCode } from '@local/app/useNewCode'
import type { Vaults } from '@local/app/vault/client'
import type { FoundCode, ReadProblem } from '@local/ui'
import type { Item } from '@y3p/import'
import { codesProblem, codesToPick, readProblem } from '@local/app/import/join'
import { useNewCode } from '@local/app/useNewCode'
import { untilLocked } from '@local/app/vault/locked'
import { wipe } from '@local/app/vault/protocol'
import { PickCode, PopupBox, ScannedCode, ScanPage } from '@local/ui'
import { websiteAddress } from '@y3p/core'
import { computed, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import { capture } from '../capture'
import { handOver } from '../import/picture'

/** Scans the page behind the popup, from the picture to the saved code. */
const { vaults, forms, number } = defineProps<{ vaults: Vaults, forms: Forms, number: number }>()
const emit = defineEmits<{ saved: [code: SavedCode], camera: [], close: [] }>()

const problem = ref<ReadProblem | null>(null)
/** Several to pick from: those that can be added come first, in the order of `items`. */
const codes = shallowRef<FoundCode[]>([])
let items: Item[] = []
let picture: Uint8Array<ArrayBuffer> | undefined
const website = ref<string | null>(null)

const { form, values, state, open, change, moveTo, save, cancel } = useNewCode(forms, saved => saved
  ? emit('saved', saved)
  : emit('close'))
const writable = computed(() => vaults.views.value.filter(({ open, readOnly, removed }) => open && !readOnly && !removed))

function drop(): void {
  picture?.fill(0)
  picture = undefined
  wipe(items)
  items = []
  codes.value = []
}
// From the form on, its own vault counts.
const stop = untilLocked(vaults, number)
stop.signal.addEventListener('abort', () => {
  drop()
  if (!form.value)
    emit('close')
})
onBeforeUnmount(() => stop.abort())

async function scan(): Promise<void> {
  drop()
  problem.value = null
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true })
  website.value = tab?.url
    ? websiteAddress(tab.url)
    : null
  let captured
  try {
    captured = await capture(stop.signal, number)
  }
  catch {
    if (!stop.signal.aborted)
      problem.value = 'failed'
    return
  }
  if (stop.signal.aborted) {
    wipe(captured)
    return
  }
  switch (captured.state) {
    case 'handedOver':
      return
    case 'noPage':
      problem.value = 'noPage'
      return
    case 'notAllowed':
      problem.value = 'noAccess'
      return
    case 'failed':
      ({ picture } = captured)
      problem.value = readProblem(captured.problem, 'picture')
      return
  }

  const { codes: read } = captured
  ;({ picture } = captured)
  const found = read.flatMap(code => 'found' in code
    ? code.found
    : [])
  items = found.flatMap(({ entries }) => entries)
  const hasRefused = found.some(({ refused }) => refused.length)
  const why = codesProblem(read)
  if (!items.length) {
    problem.value = hasRefused
      ? 'unsupported'
      : why
  }
  // Beside a website only: many pages have such a code too.
  else if (items.length === 1 && why !== 'kit' && !hasRefused) {
    await pick(0)
  }
  else {
    codes.value = codesToPick(read)
  }
}
onMounted(scan)

async function pick(index: number): Promise<void> {
  const [item] = items.splice(index, 1)
  // A second click
  if (!item)
    return
  try {
    if (!await open(item, number))
      problem.value = 'unsupported'
  }
  catch {
    problem.value = 'failed'
  }
  drop()
}

async function draw(): Promise<void> {
  if (!picture)
    return
  const isGiven = await handOver(picture, 'box', stop.signal, number).catch(() => null)
  if (isGiven === false)
    problem.value = 'noPage'
}
</script>

<template>
  <ScannedCode
    v-if="form"
    :vault="form.vault"
    :values="values"
    :vaults="writable"
    :website="website"
    :saving="state.saving"
    :failed="state.failed"
    @update:vault="moveTo"
    @update:values="change"
    @save="save"
    @cancel="cancel"
  />
  <PopupBox v-else>
    <PickCode v-if="codes.length && !problem" :codes="codes" @pick="pick" @cancel="$emit('close')" />
    <ScanPage v-else :problem="problem" @again="scan" @draw="draw" @camera="$emit('camera')" @cancel="$emit('close')" />
  </PopupBox>
</template>
