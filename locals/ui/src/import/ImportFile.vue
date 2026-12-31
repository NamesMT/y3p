<script setup lang="ts">
import type { Key } from '@local/locales'
import type { FileSource, ReadProblem } from '../model'
import { t } from '@local/locales'
import Sheet from '../lib/Sheet.vue'
import { Button } from '../parts'
import OpenFile from './OpenFile.vue'
import ProblemNotice from './ProblemNotice.vue'
import { sourceName } from './texts'

defineProps<{
  into: string
  source: FileSource
  reading?: boolean
  problem?: ReadProblem | null
}>()

const emit = defineEmits<{ file: [file: File], back: [] }>()

const about = {
  '2fas': 'import.file2fas',
  'authenticator': 'import.fileAuthenticator',
  'bitwarden': 'import.fileBitwarden',
  'passwords': 'import.filePasswords',
  'y3p': 'import.fileY3p',
} as const satisfies Record<FileSource, Key>
</script>

<template>
  <Sheet :title="sourceName(source)" :context="t('import.into', { vault: into })">
    <p>{{ t(about[source]) }}</p>
    <p v-if="source === 'passwords' || source === 'y3p'">
      {{ t('import.fileNotEncrypted') }}
    </p>
    <ProblemNotice :problem="problem" />
    <div class="flex flex-wrap gap-2.5">
      <OpenFile :loading="reading" @file="file => emit('file', file)">
        {{ t('import.openFile') }}
      </OpenFile>
      <Button kind="quiet" data-back @click="emit('back')">
        {{ t('common.back') }}
      </Button>
    </div>
    <p class="text-small text-muted-foreground">
      {{ t('import.fileAbout') }}
    </p>
  </Sheet>
</template>
