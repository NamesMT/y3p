<script setup lang="ts">
import { t } from '@local/locales'
import { LockKeyhole } from '@lucide/vue'
</script>

<!-- In place of a secret that needs the master password, the kit or biometrics/passkey -->
<template>
  <span class="inline-flex items-center gap-1.5 text-muted-foreground"><LockKeyhole class="size-[1em] shrink-0" />{{ t('locked.value') }}</span>
</template>
