<script setup lang="ts">
import type { Key } from '@local/locales'
import type { S3Values } from '../model'
import { t } from '@local/locales'
import { computed } from 'vue'
import { Checkbox, Field, Input, SecretInput } from '../parts'

/** The settings of S3-compatible storage, to connect a vault or to find one. */
const { wrong } = defineProps<{
  /** Which one is wrong, by the check of the app or because it is empty */
  wrong?: keyof S3Values | null
}>()
const values = defineModel<S3Values>({ required: true })

const errors = {
  address: 'syncSetup.wrongAddress',
  region: 'syncSetup.typeRegion',
  bucket: 'syncSetup.typeBucket',
  folder: 'syncSetup.wrongFolder',
  keyId: 'syncSetup.typeKeyId',
  secret: 'syncSetup.typeSecretKey',
  pathStyle: 'syncSetup.needsPathStyle',
} as const satisfies Record<keyof S3Values, Key>
const error = computed(() => wrong
  ? {
      [wrong]: t(errors[wrong]),
    } as Partial<Record<keyof S3Values, string>>
  : {})
function set<K extends keyof S3Values>(key: K, value: S3Values[K]) {
  values.value = { ...values.value, [key]: value }
}
</script>

<template>
  <Field :label="t('syncSetup.address')" required :hint="t('syncSetup.addressHint')" :error="error.address">
    <Input :model-value="values.address" inputmode="url" placeholder="https://" @update:model-value="value => set('address', value)" />
  </Field>
  <div class="flex flex-wrap gap-2.5">
    <Field :label="t('syncSetup.bucket')" required class="min-w-45 flex-1" :error="error.bucket">
      <Input :model-value="values.bucket" @update:model-value="value => set('bucket', value)" />
    </Field>
    <Field :label="t('syncSetup.region')" required class="min-w-45 flex-1" :error="error.region">
      <Input :model-value="values.region" @update:model-value="value => set('region', value)" />
    </Field>
  </div>
  <Field :label="t('syncSetup.folder')" :error="error.folder">
    <Input :model-value="values.folder" @update:model-value="value => set('folder', value)" />
  </Field>
  <Field :label="t('syncSetup.keyId')" required :error="error.keyId">
    <Input :model-value="values.keyId" @update:model-value="value => set('keyId', value)" />
  </Field>
  <Field :label="t('syncSetup.secretKey')" required :error="error.secret">
    <SecretInput :model-value="values.secret" @update:model-value="value => set('secret', value)" />
  </Field>
  <div>
    <Checkbox
      :model-value="values.pathStyle"
      :label="t('syncSetup.pathStyle')"
      :hint="t('syncSetup.pathStyleHint')"
      @update:model-value="value => set('pathStyle', value === true)"
    />
    <p v-if="error.pathStyle" class="mt-1.25 text-small text-warning font-semibold">
      {{ error.pathStyle }}
    </p>
  </div>
</template>
