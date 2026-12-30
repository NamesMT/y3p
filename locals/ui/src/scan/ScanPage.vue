<script setup lang="ts">
import type { ReadProblem } from '../model'
import { t } from '@local/locales'
import { computed } from 'vue'
import ProblemNotice from '../import/ProblemNotice.vue'
import Sheet from '../lib/Sheet.vue'
import { Button, Progress } from '../parts'

/** In the popup, while the picture of the page is read, and if that gave no code. */
const { problem } = defineProps<{
  /** `null` while it is read */
  problem: ReadProblem | null
}>()
const emit = defineEmits<{ again: [], draw: [], camera: [], cancel: [] }>()

/** Only if there is a picture in which a code could be */
const canDraw = computed(() => problem === 'nothing' || problem === 'notSetup' || problem === 'slow')
</script>

<template>
  <Sheet :key="String(problem)" :title="problem === null ? t('scan.scanning') : problem === 'nothing' ? t('scan.nothingFound') : t('scan.notScanned')">
    <Progress v-if="problem === null" :label="t('scan.scanning')" :value="null" :max="1" />
    <p v-else-if="problem === 'nothing'">
      {{ t('scan.zoom') }}
    </p>
    <ProblemNotice v-else :problem="problem" />
    <div class="flex flex-wrap gap-2.5">
      <Button v-if="problem" @click="emit('again')">
        {{ t('scan.again') }}
      </Button>
      <Button kind="quiet" @click="emit('cancel')">
        {{ t('common.cancel') }}
      </Button>
    </div>
    <div v-if="problem" class="grid justify-items-start gap-2.5 border-t pt-4">
      <template v-if="canDraw">
        <p>{{ t('scan.stillNothing') }}</p>
        <Button kind="quiet" @click="emit('draw')">
          {{ t('scan.drawBox') }}
        </Button>
      </template>
      <p>{{ t('scan.elsewhere') }}</p>
      <Button kind="quiet" @click="emit('camera')">
        {{ t('scan.useCamera') }}
      </Button>
      <p class="text-small text-muted-foreground">
        {{ canDraw ? t('scan.bothOpenPage') : t('scan.opensPage') }}
      </p>
    </div>
  </Sheet>
</template>
