<script setup lang="ts">
import { t } from '@local/locales'
import { Button } from '../parts'

defineProps<{ vault: string, readOnly?: boolean }>()
defineEmits<{ import: [], export: [], plain: [] }>()
</script>

<template>
  <div class="grid justify-items-start gap-2.5">
    <h3 class="font-650">
      {{ t('settings.import') }}
    </h3>
    <p>{{ t('settings.importAbout', { vault }) }}</p>
    <p v-if="readOnly" class="text-muted-foreground">
      {{ t('settings.importReadOnly', { vault }) }}
    </p>
    <Button v-else kind="quiet" @click="$emit('import')">
      {{ t('settings.importNow') }}
    </Button>
  </div>
  <div class="grid justify-items-start gap-2.5 border-t pt-4">
    <h3 class="font-650">
      {{ t('settings.export') }}
    </h3>
    <p>{{ t('settings.exportAbout', { vault }) }}</p>
    <Button kind="quiet" @click="$emit('export')">
      {{ t('common.exportNow') }}
    </Button>
    <p class="mt-2">
      {{ t('settings.plainAbout') }}
    </p>
    <Button kind="quiet" @click="$emit('plain')">
      {{ t('plainExport.title') }}
    </Button>
  </div>
</template>
