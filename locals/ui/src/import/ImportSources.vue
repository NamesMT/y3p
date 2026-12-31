<script setup lang="ts">
import type { Key } from '@local/locales'
import type { ImportSource } from '../model'
import { t } from '@local/locales'
import Sheet from '../lib/Sheet.vue'
import { Button } from '../parts'
import Choice from './Choice.vue'
import { sourceName } from './texts'

/** The first step of an import. `google` and `codes` go on with `Camera`, the others with `ImportFile`. */
defineProps<{ into: string }>()
const emit = defineEmits<{ choose: [source: ImportSource], cancel: [] }>()

const hints = {
  'google': 'import.fromGoogle',
  '2fas': 'import.from2fas',
  'authenticator': 'import.fromAuthenticator',
  'bitwarden': 'import.fromBitwarden',
  'codes': 'import.fromCodes',
  'passwords': 'import.fromPasswords',
  'y3p': 'import.fromY3p',
} as const satisfies Record<ImportSource, Key>
</script>

<template>
  <Sheet :title="t('import.sourcesTitle')" :context="t('import.into', { vault: into })">
    <ul class="grid gap-2.5">
      <li v-for="(hint, source) in hints" :key="source">
        <Choice :label="sourceName(source)" :hint="t(hint)" @click="emit('choose', source)" />
      </li>
    </ul>
    <p class="text-small text-muted-foreground">
      {{ t('import.sourcesAbout') }}
    </p>
    <div>
      <Button kind="quiet" data-back @click="emit('cancel')">
        {{ t('common.cancel') }}
      </Button>
    </div>
  </Sheet>
</template>
