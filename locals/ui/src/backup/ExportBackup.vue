<script setup lang="ts">
import type { KitView } from '../model'
import { t } from '@local/locales'
import { computed } from 'vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { Button, Notice } from '../parts'

const { vault, entries, kit, result } = defineProps<{
  vault: string
  /** How many are in the vault, without the trash */
  entries: number
  /** The kit that the user has, or `null` without one */
  kit: Pick<KitView, 'id' | 'kind'> | null
  /** Whether the browser lets us choose the place, and read the file back */
  canCheck: boolean
  working?: boolean
  /** Of the last try, also beside the `result` of an earlier one. Nothing before each new one. */
  problem?: string
  /** `saved` only after the file was read back and is the same. `handed`: the browser has it, and the user has to choose it again. */
  result?: { state: 'saved' | 'handed', file: string } | null
}>()
/** `export` comes straight from the click, as Chrome wants it. */
defineEmits<{ export: [], choose: [], kit: [], add: [], skip: [], done: [] }>()

const title = computed(() => {
  if (result) {
    return result.state === 'saved'
      ? t('backup.saved')
      : t('backup.chooseAgain')
  }
  return entries
    ? t('backup.exportTitle')
    : t('backup.nothingYet')
})
</script>

<template>
  <Sheet :title="title" :context="t('backup.context', { vault })">
    <p v-if="result?.state === 'handed'" class="wrap-anywhere">
      {{ t('backup.handedAbout', { file: result.file }) }}
    </p>
    <template v-else-if="result">
      <p class="wrap-anywhere">
        {{ t('backup.savedAbout', { file: result.file }) }}
      </p>
      <p v-if="kit">
        {{ t('backup.putAway', { kit: kit.id, kind: kit.kind }) }}
      </p>
      <Notice v-else warning :title="t('backup.onlyHere')">
        {{ t('backup.onlyHereAbout') }}
      </Notice>
    </template>
    <p v-else-if="!entries">
      {{ t('backup.empty', { vault }) }}
    </p>
    <template v-else>
      <p>
        {{ kit ? t('backup.holdsWithKit', { vault, kit: kit.id, kind: kit.kind }) : t('backup.holds', { vault }) }}
      </p>
      <Notice v-if="!kit" warning :title="t('backup.noKitTitle')">
        {{ t('backup.noKitAbout') }}
      </Notice>
      <Notice v-if="canCheck" :title="t('backup.chromeWarns')">
        {{ t('backup.chromeWarnsAbout') }}
      </Notice>
      <Notice v-else :title="t('backup.cantCheck')">
        {{ t('backup.cantCheckAbout') }}
      </Notice>
    </template>
    <Problem :title="result?.state === 'handed' ? t('backup.notCounted') : t('backup.notSaved')" :text="problem" />

    <template #actions>
      <template v-if="result?.state === 'handed'">
        <Button :loading="working" @click="$emit('choose')">
          {{ t('backup.choose') }}
        </Button>
        <Button kind="quiet" :disabled="working" @click="$emit('export')">
          {{ t('backup.exportAgain') }}
        </Button>
        <Button kind="link" :disabled="working" data-back @click="$emit('done')">
          {{ t('common.notNow') }}
        </Button>
      </template>
      <template v-else-if="result">
        <Button v-if="!kit" :disabled="working" @click="$emit('kit')">
          {{ t('common.saveKit') }}
        </Button>
        <Button :kind="kit ? 'main' : 'quiet'" :disabled="working" data-back @click="$emit('done')">
          {{ t('common.done') }}
        </Button>
      </template>
      <template v-else-if="!entries">
        <Button @click="$emit('add')">
          {{ t('backup.addEntry') }}
        </Button>
        <Button kind="link" data-back @click="$emit('done')">
          {{ t('common.notNow') }}
        </Button>
      </template>
      <template v-else>
        <Button v-if="!kit" :disabled="working" @click="$emit('kit')">
          {{ t('common.saveKit') }}
        </Button>
        <Button :kind="kit ? 'main' : 'quiet'" :loading="working" @click="$emit('export')">
          {{ kit ? t('common.exportNow') : t('backup.exportAnyway') }}
        </Button>
        <Button kind="link" :disabled="working" data-back @click="$emit('skip')">
          {{ t('common.skipForNow') }}
        </Button>
      </template>
    </template>
  </Sheet>
</template>
