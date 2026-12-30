<script setup lang="ts">
import { t } from '@local/locales'
import { ref } from 'vue'
import Sheet from '../lib/Sheet.vue'
import T from '../lib/T.vue'
import { Button, Field, SecretInput } from '../parts'

/** Of the file of the other app. It is given on exactly as it was typed. */
defineProps<{
  into: string
  /** The name of the file */
  file: string
  opening?: boolean
  wrong?: boolean
}>()
const emit = defineEmits<{ open: [password: string], back: [] }>()

const password = ref('')
</script>

<template>
  <Sheet :title="t('import.passwordTitle')" :context="t('import.into', { vault: into })">
    <p>
      <T k="import.passwordAbout" :v="{ file }">
        <template #file="{ text }">
          <bdi class="font-semibold">{{ text }}</bdi>
        </template>
      </T>
    </p>
    <form class="grid gap-4" @submit.prevent="emit('open', password)">
      <Field
        id="file-password"
        :label="t('import.passwordLabel')"
        :error="wrong && !opening ? t('import.passwordWrong') : undefined"
      >
        <SecretInput v-model="password" />
      </Field>
      <div class="flex flex-wrap gap-2.5">
        <Button type="submit" :loading="opening" :disabled="!password">
          {{ t('import.open') }}
        </Button>
        <Button kind="quiet" data-back @click="emit('back')">
          {{ t('common.back') }}
        </Button>
      </div>
    </form>
  </Sheet>
</template>
