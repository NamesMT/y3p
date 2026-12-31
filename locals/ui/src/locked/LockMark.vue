<script setup lang="ts">
import { t } from '@local/locales'
import { LockKeyhole } from '@lucide/vue'
</script>

<!-- Beside the name of an entry with the extra lock -->
<template>
  <span class="inline-flex align-[-0.1em] text-muted-foreground"><LockKeyhole class="size-[0.95em]" /><span class="sr-only">{{ t('locked.name') }}</span></span>
</template>
